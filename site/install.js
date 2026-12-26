const command = document.querySelector("#install-command");
const copy = document.querySelector("#copy-install");
const status = document.querySelector("#install-copy-status");
const strings = {
  en: {
    copied: "Copied",
    copiedStatus: "Install command copied.",
    manualStatus: "Command selected. Copy it manually.",
  },
  "zh-Hans": {
    copied: "已复制",
    copiedStatus: "已复制安装命令。",
    manualStatus: "已选中命令，请手动复制。",
  },
  "zh-Hant": {
    copied: "已複製",
    copiedStatus: "已複製安裝命令。",
    manualStatus: "已選取命令，請手動複製。",
  },
  ja: {
    copied: "コピー済み",
    copiedStatus: "インストールコマンドをコピーしました。",
    manualStatus: "コマンドを選択しました。手動でコピーしてください。",
  },
  ms: {
    copied: "Disalin",
    copiedStatus: "Perintah pemasangan disalin.",
    manualStatus: "Perintah dipilih. Salin secara manual.",
  },
};
const copyStrings = strings[document.documentElement.lang] || strings.en;
const label = copy.textContent;

if (navigator.clipboard) {
  copy.hidden = false;
  copy.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(command.textContent);
      copy.textContent = copyStrings.copied;
      status.className = "visually-hidden";
      status.textContent = copyStrings.copiedStatus;
    } catch {
      window.getSelection().selectAllChildren(command);
      copy.textContent = label;
      status.className = "fine";
      status.textContent = copyStrings.manualStatus;
    }
  });
}
