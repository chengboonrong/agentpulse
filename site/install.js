const command = document.querySelector("#install-command");
const copy = document.querySelector("#copy-install");
const status = document.querySelector("#install-copy-status");
const chinese = document.documentElement.lang === "zh-Hans";
const label = copy.textContent;

if (navigator.clipboard) {
  copy.hidden = false;
  copy.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(command.textContent);
      copy.textContent = chinese ? "已复制" : "Copied";
      status.className = "visually-hidden";
      status.textContent = chinese ? "已复制安装命令。" : "Install command copied.";
    } catch {
      window.getSelection().selectAllChildren(command);
      copy.textContent = label;
      status.className = "fine";
      status.textContent = chinese ? "已选中命令，请手动复制。" : "Command selected. Copy it manually.";
    }
  });
}
