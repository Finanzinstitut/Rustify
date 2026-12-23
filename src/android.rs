//! Brücke zu Android: privater Speicherort und die Wiedergabe-Benachrichtigung mit
//! Cover und Tasten (auch auf dem Sperrbildschirm), siehe `android/PlaybackService.kt`.

use crate::model::Track;
use jni::{
    JNIEnv, JavaVM,
    objects::{JObject, JString, JValue},
    sys::{jint, jlong},
};
use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock},
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

const SERVICE: &str = "app.rustify.client.PlaybackService";

fn with_env<T>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>) -> anyhow::Result<T> {
    let ctx = ndk_context::android_context();
    // SAFETY: Dioxus/tao hinterlegt gültige Zeiger auf VM und Activity, bevor die App startet.
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }?;
    let activity = unsafe { JObject::from_raw(ctx.context().cast()) };
    let mut env = vm.attach_current_thread()?;
    env.push_local_frame(32)?;
    let out = f(&mut env, &activity);
    // Eine offene Java-Ausnahme würde den nächsten JNI-Aufruf abstürzen lassen.
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    // SAFETY: Es verlässt keine lokale Java-Referenz diesen Rahmen.
    unsafe { env.pop_local_frame(&JObject::null()) }?;
    Ok(out?)
}

pub fn files_dir() -> anyhow::Result<PathBuf> {
    with_env(|env, activity| {
        let file = env.call_method(activity, "getFilesDir", "()Ljava/io/File;", &[])?.l()?;
        let path: JString = env.call_method(&file, "getAbsolutePath", "()Ljava/lang/String;", &[])?.l()?.into();
        Ok(PathBuf::from(String::from(env.get_string(&path)?)))
    })
}

fn intent<'a>(env: &mut JNIEnv<'a>, activity: &JObject) -> jni::errors::Result<JObject<'a>> {
    let intent = env.new_object("android/content/Intent", "()V", &[])?;
    let name = env.new_string(SERVICE)?;
    env.call_method(
        &intent,
        "setClassName",
        "(Landroid/content/Context;Ljava/lang/String;)Landroid/content/Intent;",
        &[activity.into(), (&name).into()],
    )?;
    Ok(intent)
}

/// Öffnet die Anmeldung im Browser und hält Rustify solange wach, siehe `MainActivity.kt`.
pub fn open_login(url: &str) -> anyhow::Result<()> {
    with_env(|env, activity| {
        let url = env.new_string(url)?;
        env.call_method(activity, "openLogin", "(Ljava/lang/String;)V", &[(&url).into()])?;
        Ok(())
    })
}

/// Anmeldung beendet. Mit `back` holt sich Rustify wieder nach vorne.
pub fn close_login(back: bool) {
    let r = with_env(|env, activity| {
        env.call_method(activity, "closeLogin", "(Z)V", &[JValue::Bool(back.into())])?;
        Ok(())
    });
    if let Err(e) = r {
        log::warn!("Anmeldung schließen: {e}");
    }
}

/// Zeigt den Titel in der Benachrichtigung und hält die App beim Abspielen wach.
pub fn show(t: &Track, playing: bool, position: u64) {
    let extras = [
        ("title", t.name.clone()),
        ("artist", t.byline()),
        ("cover", t.cover(300).unwrap_or_default()),
    ];
    let duration = t.duration_ms;
    let r = with_env(|env, activity| {
        let intent = intent(env, activity)?;
        for (k, v) in &extras {
            let (k, v) = (env.new_string(k)?, env.new_string(v)?);
            let sig = "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;";
            env.call_method(&intent, "putExtra", sig, &[(&k).into(), (&v).into()])?;
        }
        for (k, v) in [("duration", duration), ("position", position)] {
            let k = env.new_string(k)?;
            let sig = "(Ljava/lang/String;J)Landroid/content/Intent;";
            env.call_method(&intent, "putExtra", sig, &[(&k).into(), JValue::Long(v as i64)])?;
        }
        let k = env.new_string("playing")?;
        let sig = "(Ljava/lang/String;Z)Landroid/content/Intent;";
        env.call_method(&intent, "putExtra", sig, &[(&k).into(), JValue::Bool(playing.into())])?;
        let sig = "(Landroid/content/Intent;)Landroid/content/ComponentName;";
        // Nicht startForegroundService: das verbietet Android aus dem Hintergrund, auch wenn der
        // Dienst schon läuft. In den Vordergrund hebt er sich selbst.
        env.call_method(activity, "startService", sig, &[(&intent).into()])?;
        Ok(())
    });
    if let Err(e) = r {
        log::warn!("Benachrichtigung: {e}");
    }
}

pub fn hide() {
    let r = with_env(|env, activity| {
        let intent = intent(env, activity)?;
        env.call_method(activity, "stopService", "(Landroid/content/Intent;)Z", &[(&intent).into()])?;
        Ok(())
    });
    if let Err(e) = r {
        log::warn!("Benachrichtigung: {e}");
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Command {
    Play,
    Pause,
    Next,
    Previous,
    Seek(u64),
}

type Channel = (UnboundedSender<Command>, Mutex<Option<UnboundedReceiver<Command>>>);
static COMMANDS: OnceLock<Channel> = OnceLock::new();

fn channel() -> &'static Channel {
    COMMANDS.get_or_init(|| {
        let (tx, rx) = unbounded_channel();
        (tx, Mutex::new(Some(rx)))
    })
}

/// Tastendrücke aus Benachrichtigung, Sperrbildschirm und Kopfhörern. Nur einmal abholbar.
pub fn commands() -> Option<UnboundedReceiver<Command>> {
    channel().1.lock().unwrap().take()
}

/// Wird aus `PlaybackService.kt` aufgerufen.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_rustify_client_PlaybackService_command(
    _env: JNIEnv,
    _service: JObject,
    code: jint,
    arg: jlong,
) {
    let cmd = match code {
        0 => Command::Play,
        1 => Command::Pause,
        2 => Command::Next,
        3 => Command::Previous,
        4 => Command::Seek(arg.max(0) as u64),
        _ => return,
    };
    let _ = channel().0.send(cmd);
}
