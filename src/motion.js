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
}
