const command = document.querySelector("#install-command");
const copy = document.querySelector("#copy-install");
const status = document.querySelector("#install-copy-status");

if (navigator.clipboard) {
  copy.hidden = false;
  copy.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(command.textContent);
      copy.textContent = "Copied";
      status.className = "visually-hidden";
      status.textContent = "Install command copied.";
    } catch {
      window.getSelection().selectAllChildren(command);
      copy.textContent = "Copy";
      status.className = "fine";
      status.textContent = "Command selected. Copy it manually.";
    }
  });
}
