// Dioxus zeichnet mit requestAnimationFrame und wartet auf das Ergebnis. Bei ausgeschaltetem
// Display gibt es keine Bilder mehr, dann bliebe die ganze App samt Wiedergabe stehen.
// Deshalb läuft der Rückruf im Hintergrund auch ohne Bild.
{
  const frame = window.requestAnimationFrame.bind(window);
  const open = new Map();
  let last = 0;
  // Anders als setTimeout wird ein MessageChannel im Hintergrund nicht gebremst.
  const soon = new MessageChannel();
  const run = (id) => {
    const cb = open.get(id);
    if (open.delete(id)) cb(performance.now());
  };
  soon.port1.onmessage = (e) => run(e.data);
  window.requestAnimationFrame = (cb) => {
    const id = ++last;
    open.set(id, cb);
    if (document.hidden) soon.port2.postMessage(id);
    else {
      frame(() => run(id));
      setTimeout(run, 500, id);
    }
    return id;
  };
  window.cancelAnimationFrame = (id) => open.delete(id);
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) for (const id of open.keys()) soon.port2.postMessage(id);
  });
}
