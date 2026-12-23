// Kleine Bewegungen, die nur das Bild betreffen und den Zustand in Rust nichts angehen.
if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
  const spring = "cubic-bezier(.2,1.5,.4,1)";
  // Cover blenden ein, sobald sie geladen sind.
  document.addEventListener("load", (e) => {
    const img = e.target;
    if (img.tagName !== "IMG" || !img.closest(".cover")) return;
    img.animate([{ opacity: 0, transform: "scale(1.06)" }, { opacity: 1, transform: "none" }], { duration: 380, easing: "ease-out" });
  }, true);
  // Das Herz hüpft beim Antippen.
  document.addEventListener("click", (e) => {
    const heart = e.target.closest && e.target.closest(".heart");
    if (!heart) return;
    heart.firstElementChild?.animate(
      [{ transform: "scale(1)" }, { transform: "scale(.6)", offset: 0.25 }, { transform: "scale(1.35)", offset: 0.6 }, { transform: "scale(1)" }],
      { duration: 460, easing: "ease-out" });
    heart.animate(
      [{ boxShadow: "0 0 0 0 var(--a)", opacity: 1 }, { boxShadow: "0 0 0 14px transparent", opacity: 1 }],
      { duration: 460, easing: spring });
  }, true);
  // Cover und kleiner Player folgen dem Finger und federn zurück.
  let drag = null;
  document.addEventListener("touchstart", (e) => {
    const el = e.touches.length === 1 && e.target.closest && e.target.closest(".swipe");
    drag = el ? { el, x: e.touches[0].clientX, y: e.touches[0].clientY } : null;
  }, { passive: true, capture: true });
  document.addEventListener("touchmove", (e) => {
    if (!drag) return;
    const dx = e.touches[0].clientX - drag.x, dy = e.touches[0].clientY - drag.y;
    if (Math.abs(dx) > Math.abs(dy)) drag.el.style.translate = `${dx * 0.45}px`;
  }, { passive: true, capture: true });
  const release = () => {
    if (!drag) return;
    const { el } = drag, from = el.style.translate;
    drag = null;
    el.style.translate = "";
    if (from) el.animate([{ translate: from }, { translate: "0px" }], { duration: 380, easing: "cubic-bezier(.2,1.35,.4,1)" });
  };
  document.addEventListener("touchend", release, true);
  document.addEventListener("touchcancel", release, true);
}
