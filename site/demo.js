const demo = document.querySelector("#demo");
const watch = document.querySelector(".watch");
const video = demo.querySelector("video");

if (demo.showModal) {
  watch.addEventListener("click", (event) => {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    demo.showModal();
    // Keep native controls available if the browser blocks playback.
    video.play().catch(() => {});
  });
  demo.addEventListener("close", () => video.pause());
  demo.addEventListener("click", (event) => {
    if (event.target === demo) demo.close();
  });
}
