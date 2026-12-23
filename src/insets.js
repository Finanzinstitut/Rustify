// Android zeichnet Rustify bis an den Bildschirmrand. Wie viel Platz Status- und
// Navigationsleiste sowie Tastatur brauchen, meldet MainActivity.kt.
{
  const root = document.documentElement;
  window.rustifyInsetsChanged = () => {
    const v = window.rustifyInsets && window.rustifyInsets.get();
    if (!v) return;
    const [top, right, bottom, left, keyboard] = v.split(",").map(Number);
    for (const [k, n] of Object.entries({ sat: top, sar: right, sab: bottom, sal: left, kb: keyboard }))
      root.style.setProperty("--" + k, n + "px");
    root.toggleAttribute("data-kb", keyboard > 0);
  };
  window.rustifyInsetsChanged();
}
