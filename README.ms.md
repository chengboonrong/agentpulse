<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/icon-dark.png">
    <img src="assets/logo/icon-light.png" width="128" height="128" alt="Ikon AgentPulse: wajah kucing piksel mengintai dari bahagian bawah">
  </picture>
</p>

# AgentPulse

[English](README.md) · [简体中文](README.zh-Hans.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · Bahasa Melayu · [Laman web AgentPulse](https://agentpulse.snitco.com/ms/)

Perhatikan ejen anda bekerja. Aplikasi macOS asli yang memaparkan aktiviti semasa ejen pengekodan AI pada Mac ini:
token, anggaran kos, tempoh berjalan, CPU dan memori, dengan seekor kucing piksel bagi setiap ejen yang gerak-gerinya
mengikut aktiviti sebenar ejen tersebut.

<p align="center">
  <a href="https://agentpulse.snitco.com/video/agentpulse-en.mp4">
    <img src="site/video/agentpulse-en.png" width="640" alt="Tiga kucing piksel menunjukkan sesi yang sedang bekerja, menunggu anda atau melahu"><br>
    <strong>▶ Tonton demo 24 saat AgentPulse (Inggeris)</strong>
  </a>
</p>

Ini ialah binaan awal: menyokong sesi **Claude Code**, **Codex CLI**, **OpenCode**, **Grok CLI**,
**Qwen Code** dan **Gemini CLI**, lima skrin (Ringkasan, Sesi dengan butiran setiap sesi, Penggunaan,
Pembersihan dan Penampilan), kucing bar menu, jalur desktop 8-bit di atas Dock, serta widget desktop.
Lihat [docs/roadmap.md](docs/roadmap.md) untuk ciri yang sudah dan belum dibina.

![Ringkasan, gelap](docs/screenshots/dark/overview.png)

## Tangkapan skrin

Mod tangkapan skrin aplikasi memaparkan tetingkap Mac dengan sesi sampel Claude Code dan Codex.
Paparan widget juga menggunakan data sampel.

### Tetingkap

| Ringkasan, cerah | Sesi |
|---|---|
| ![Ringkasan, cerah](docs/screenshots/light/overview.png) | ![Sesi](docs/screenshots/dark/sessions.png) |
| **Saiz minimum, 880 × 560.** Lebih sedikit lajur, tiada tatal mendatar. | **Tiada ejen.** Keadaan kosong. |
| ![Ringkasan pada saiz minimum](docs/screenshots/light/overview-min.png) | ![Ringkasan kosong](docs/screenshots/light/overview-empty.png) |
| **Penggunaan.** Anggaran kos harian, kecekapan cache, garis masa hari ini. | **Butiran sesi.** Saiz konteks setiap permintaan dan kos terkumpul. |
| ![Penggunaan](docs/screenshots/light/usage.png) | ![Butiran sesi](docs/screenshots/light/session-detail.png) |
| **Penampilan.** Pilih pelari pecut, corak bulu dan warna mata. | |
| ![Penampilan](docs/screenshots/dark/cats.png) | |

### Bar menu

Di sebelah bilangan ejen aktif, kucing berubah gaya mengikut aktiviti keseluruhan.
Secara lalai, kucing kekal pegun antara perubahan, termasuk selepas naik taraf.
Hidupkan **Tetapan → Animasi → Animasikan kucing di bar menu** untuk melihat kucing
berlari dan memecut pada kelajuan yang disimpan. Ancang-ancang dan gelinciran hanya
kelihatan apabila animasi dihidupkan. Pratonton pada bar cerah dan gelap dibesarkan 8×.

| Tidur | Duduk | Memandang sekeliling | Berlari | Ancang-ancang | Memecut | Tergelincir |
|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| ![Tidur](docs/screenshots/menubar/sleeping.png) | ![Duduk](docs/screenshots/menubar/sitting.png) | ![Memandang sekeliling](docs/screenshots/menubar/lookingaround.png) | ![Berlari](docs/screenshots/menubar/running.png) | ![Ancang-ancang](docs/screenshots/menubar/windup.png) | ![Memecut](docs/screenshots/menubar/sprinting.png) | ![Tergelincir](docs/screenshots/menubar/skid.png) |
| Tiada ejen | Melahu | Menunggu anda | Sedang bekerja | Sebelum pecutan | Output tinggi | Berhenti |

### Jalur desktop

Jalur 8-bit pilihan yang berlabuh di atas Dock, dengan seekor kucing piksel di mejanya bagi setiap ejen aktif:
menaip ketika bekerja, memecut ketika output tinggi, tanda "!" ketika menunggu anda, dan tidur ketika melahu.
Mod Nipis (76 pt) dan Penuh (176 pt, dengan dinding bata dan rak pelayan); HUD di sebelah kanan memaparkan angka hari ini.
Layangkan penuding atau klik kucing untuk melihat projek, model, token dan kosnya.

![Jalur desktop, Nipis, dengan popover kucing terbuka](docs/screenshots/strip/slim.png)
![Jalur desktop, Penuh, dengan popover kucing terbuka](docs/screenshots/strip/full.png)

### Widget

<p>
  <img src="docs/screenshots/widgets/data-small-light.png" alt="Widget kecil, cerah" height="170">
  <img src="docs/screenshots/widgets/data-small-dark.png" alt="Widget kecil, gelap" height="170">
  <img src="docs/screenshots/widgets/data-small-accented.png" alt="Widget kecil, gaya beraksen" height="170">
</p>
<p>
  <img src="docs/screenshots/widgets/data-medium-light.png" alt="Widget sederhana, cerah" height="170">
  <img src="docs/screenshots/widgets/data-medium-dark.png" alt="Widget sederhana, gelap" height="170">
</p>
<p>
  <img src="docs/screenshots/widgets/stale-medium-light.png" alt="Widget sederhana dengan data lapuk" height="170">
  <img src="docs/screenshots/widgets/not-running-medium-light.png" alt="Widget sederhana apabila AgentPulse tidak berjalan" height="170">
</p>

Saiz kecil dan sederhana dalam gaya cerah, gelap dan beraksen; diikuti keadaan data lapuk (tiada data selama 75 minit)
dan keadaan aplikasi tidak berjalan.

### Kucing bergerak

Gelung sprite pada pemasaan bingkai sebenar, di atas latar separuh cerah dan separuh gelap. Pecutan hanya muncul
ketika output tinggi, dengan ancang-ancang apabila bermula dan tergelincir apabila berhenti.

Buka **Penampilan → Pilihan pecut** untuk pratonton kucing, anjing, arnab, basikal atau motosikal.
Setiap pilihan mempunyai tiga pilihan warna yang disimpan. Pelari yang dipilih beranimasi pada Mac,
telefon berpasangan dan Apple Watch semasa pecutan. Widget memaparkan bingkai pegun. [Persediaan Apple Watch](ios/README.md#apple-watch)

| Berlari | Ancang-ancang | Memecut | Tergelincir |
|:-:|:-:|:-:|:-:|
| <img src="assets/cats/anim-running.png" alt="Kitaran berlari" width="128"> | <img src="assets/cats/anim-windup.png" alt="Ancang-ancang" width="128"> | <img src="assets/cats/anim-sprinting.png" alt="Pecutan" width="128"> | <img src="assets/cats/anim-skid.png" alt="Berhenti tergelincir" width="128"> |

## Ciri-ciri

- Mengesan sesi Claude Code, Codex, OpenCode, Grok CLI, Qwen Code dan Gemini CLI, termasuk sub-ejen,
  serta menjejak transkripnya secara langsung (OpenCode dibaca daripada pangkalan data SQLite miliknya).
  Setiap baris menyatakan ejennya.
- Mengira token sekali bagi setiap respons API (Claude Code merekodkan setiap respons beberapa kali).
  Daripada fail rollout Codex, ia hanya menyimpan metadata dan membuang kandungan mesej, alat dan penaakulan.
- Menganggarkan kos daripada jadual harga yang boleh disunting. Kos sentiasa dilabel sebagai anggaran.
- Memetakan setiap sesi yang berjalan kepada prosesnya mengikut PID dan masa mula (bagi Codex, proses yang membuka fail rolloutnya),
  dan mengukur CPU serta memori residen keseluruhan pepohon prosesnya. Proses Codex yang menghoskan beberapa sesi dipaparkan
  sebagai tidak tersedia dan bukannya dibahagikan antara sesi.
- Memaparkan status daripada keadaan ejen sendiri: aktif, menunggu anda, melahu, selesai, gagal
  (Codex hanya melaporkan aktif dan melahu semasa berjalan).
- Menyimpan sejarah dalam pangkalan data SQLite setempat.
- Skrin Penggunaan: anggaran kos harian selama 30 hari mengikut ejen, kecekapan cache dan penjimatan cache,
  garis masa sesi hari ini, serta had pelan setiap ejen (Claude Code memerlukan perintah baris status di bawah
  [Had pelan Claude Code](#had-pelan-claude-code)). Mengklik sesi memaparkan saiz konteks setiap permintaan dan anggaran kos terkumpulnya.
  Hari tanpa data disimpan dilukis sebagai ruang kosong, bukan sifar.
- Membolehkan anda menggayakan kucing setiap ejen: 47 corak bulu (tabby, belang tiga, colourpoint, galaksi…)
  dan 7 warna mata dalam **Penampilan → Kucing ejen**. Widget menggunakan penampilan kucing yang dipilih.
- Menganimasikan seekor kucing bagi setiap ejen aktif: duduk apabila melahu, memandang sekeliling ketika menunggu anda,
  berlari ketika bekerja, dan pecutan gaya kartun (kaki berpusing, garisan laju, debu) ketika output tinggi.
- Jalur desktop pilihan di atas Dock (bar menu atau **Tetapan → Jalur desktop**: Mati, Nipis atau Penuh,
  kedudukan Atas Tetingkap atau Belakang Tetingkap). Ia kekal pada setiap Space, mengikut Dock apabila ia bergerak atau tersembunyi,
  dan membenarkan klik pada langit kosongnya terus ke tetingkap di bawah.
- Berada di bar menu: seekor kucing yang mengikuti aktiviti keseluruhan, bilangan ejen aktif, serta menu sesi anda,
  angka hari ini dan had pelan. Tutup tetingkap (⌘W) untuk terus mengumpul data dan menyegerak dengan telefon berpasangan
  di latar belakang. Buka semula daripada bar menu atau Dock. Keluar (⌘Q) menghentikan pengumpulan dan penyegerakan.
- Widget desktop kecil dan sederhana (lihat [macos/README.md](macos/README.md)). Kucing widget memakai corak bulu
  ejen yang diikutinya, jadi dengan tetapan lalai widget yang dipacu Codex menunjukkan kucing gelap Codex, bukan yang oren.

AgentPulse menyimpan datanya pada mesin ini melainkan anda memasangkan telefon (di bawah). Ia tidak pernah menyimpan, memaparkan
atau menghantar kandungan prom, respons atau fail. Semasa membaca log, baris penuh mungkin dimuatkan ke dalam memori;
AgentPulse hanya menyimpan metadata yang diperlukan dan membuang selebihnya. Selain permintaan untuk telefon (di bawah), ia hanya membuat satu jenis permintaan rangkaian secara automatik:
semakan kemas kini melalui HTTPS
`GET https://api.github.com/repos/chengboonrong/agentpulse/releases?per_page=10` dengan pengepala
`User-Agent: AgentPulse/<version>`, `Accept: application/vnd.github+json` dan `Accept-Language: en`,
ditambah `Accept-Encoding` piawai yang ditambah macOS. Tiada kuki, pengecam atau apa-apa maklumat tentang anda atau ejen anda dihantar;
seperti sambungan biasa, GitHub melihat alamat IP anda. GitHub membalas senarai keluaran awam AgentPulse, dan AgentPulse membaca
versi, tarikh, nota dan pautan halaman setiap keluaran. Ia menyemak setiap 2 jam secara lalai; matikan "Semak kemas kini secara automatik"
dalam Tetapan untuk menghentikannya. "Semak Sekarang" berfungsi dalam kedua-dua keadaan. Keluaran baharu memaparkan notis dalam aplikasi
dan mencetuskan pemberitahuan macOS sekali apabila kebenaran pemberitahuan sistem membenarkannya. Hanya mengklik "Pasang Kemas Kini"
(dalam notis atau Tetapan) atau item menu "Kemas Kini Tersedia" akan memulakan pemasang,
[Sparkle](https://sparkle-project.org), yang kemudiannya meminta GitHub untuk
`https://github.com/chengboonrong/agentpulse/releases/latest/download/appcast.xml` dan, setelah anda mengesahkan dalam tetingkapnya,
memuat turun `AgentPulse-<version>.zip` bagi keluaran tersebut (GitHub mengubah hala kedua-duanya ke `release-assets.githubusercontent.com`).
Permintaan ini menghantar `User-Agent: AgentPulse/<version>`, `Accept-Language: en`, pengepala `Accept` dan `Accept-Encoding` piawai,
tanpa kuki dan tanpa profil sistem. Prakeluaran tidak ditawarkan kepada Sparkle; butangnya membuka halaman keluaran GitHub.
Sparkle hanya memasang kemas kini jika tandatangannya sah, dan mengekalkan versi sedia ada jika sebaliknya. Nilai yang tidak dapat diukur
oleh AgentPulse dipaparkan sebagai tidak tersedia, bukan sifar.

Telefon (di bar sisi; pilihan, lihat [docs/mobile.md](docs/mobile.md)) tidak membuat sebarang permintaan sehinggalah anda mula
memasangkan telefon. Selepas pasangan dialih keluar atau dibatalkan, atau kodnya tamat tempoh, Mac meminta geganti
memadamkan pasangan itu, dan mencuba semula semasa aplikasi berjalan, termasuk selepas dimulakan semula, sehingga geganti mengesahkan pemadaman atau tidak lagi menerima token pasangan itu. Pemasangan melalui geganti AgentPulse di `relay.snitco.com` melainkan anda menetapkan alamat geganti sendiri.
Telefon berpasangan menerima metadata widget (sesi langsung bersama nama folder projeknya, token dan kos hari ini, kadar output, kucing)
serta penggunaan dan masa tetapan semula bagi setiap tetingkap pelan yang dilaporkan. Semuanya disulitkan hujung ke hujung untuk telefon itu.
AgentPulse tidak pernah menghantar laluan penuh, prom atau kod. Geganti menyimpan teks tersulit itu dan menyampaikan balasan tersulit daripada telefon;
ia tidak dapat membaca mana-mana daripadanya. "Sambungan terus" (dihidupkan secara lalai) turut menghantarnya terus ke telefon pada rangkaian
yang sama: Mac mengiklankan Bonjour `_agentpulse._tcp` semasa telefon berpasangan, dan sambungan disulitkan dengan kunci pasangan tersebut.

## Pemasangan

AgentPulse memerlukan macOS 14 atau lebih baharu pada Apple Silicon. Pilih salah satu cara berikut untuk memasang keluaran yang disahkan,
kemudian buka AgentPulse daripada Applications.

### Sebelum menaik taraf daripada 0.0.19 atau versi terdahulu

Kali pertama anda membuka versi ini, AgentPulse menaik taraf pangkalan data
setempat kepada skema 7. Sejarah dan caj yang direkodkan dikekalkan.
**Naik taraf ini tidak boleh dibatalkan. AgentPulse 0.0.19 dan versi terdahulu
tidak boleh membuka pangkalan data yang telah dinaik taraf.**

Pada kali pertama dibuka, termasuk melalui `--dump` atau `--bench`, AgentPulse
menyimpan sandaran peribadi yang lengkap di sebelah `agentpulse.db` sebelum
menaik taraf pangkalan data lama. Angka 6 dalam `agentpulse-schema-6-<id>.db`
ialah versi skema sebelum naik taraf. Sediakan ruang tambahan kira-kira sebesar
pangkalan data serta ruang untuk fail sementara. Setiap sandaran yang siap kekal
sehingga anda memadamnya. Jika naik taraf terganggu, mungkin ada salinan
tambahan. Jika sandaran gagal, selesaikan masalah yang dipaparkan dan buka
semula AgentPulse. Pemasangan baharu tidak menghasilkan sandaran.
Sesiapa yang boleh menulis dalam folder ini boleh mengubah sejarah dan
sandarannya, jadi folder peribadi lebih selamat.

Jika folder dikongsi atau disegerakkan, tutup semua salinan pada **setiap Mac**
dan tunggu penyegerakan selesai sebelum menaik taraf atau memulihkan data.
Kunci SQLite tidak meliputi salinan yang disegerakkan. Jika folder atau
pangkalan data ialah pautan, gunakan lokasi dan nama sebenar pangkalan data
serta fail iringannya dalam semua langkah. Jika nama fail sasaran terakhir ialah
`history`, gantikan `agentpulse.db` dengan `history` dalam langkah di bawah,
termasuk nama seperti `history-wal` dan semasa pemulihan. Semak konflik fail
di setiap pautan dahulu. Elakkan pautan keras.

Jika pangkalan data tiada atau kosong tetapi fail pemulihan masih ada, simpan
semua fail. Tutup semua salinan AgentPulse dan pulihkan pangkalan data asal
bersama fail iringan yang sepadan sebelum membuka semula aplikasi. Jangan
gabungkan fail jika anda tidak pasti fail itu sepadan.

Pada exFAT dan FAT32, AgentPulse tidak dapat menyimpan sandaran peribadi tanpa
risiko menimpa fail. Tutup semua salinan dan salin seluruh folder data termasuk
pangkalan data sebenar serta fail iringannya ke folder APFS peribadi setempat.
Semak salinan dan tetapkan AgentPulse supaya menggunakannya sebelum dibuka
semula. Simpan fail asal.

1. Sebelum mengemas kini, pilih **Keluar AgentPulse** pada bar menu. Menutup
   tetingkap sahaja membiarkan aplikasi terus berjalan. Hentikan juga semua
   salinan AgentPulse yang dijalankan melalui baris perintah.
2. Dalam Finder, pilih **Pergi → Pergi ke Folder** dan masukkan
   `~/Library/Application Support/AgentPulse`. Jika anda menetapkan
   `AGENTPULSE_DATA_DIR`, buka direktori itu.
3. **Sandaran manual (pilihan).** Buat folder peribadi baharu di luar direktori data. Salin `agentpulse.db`
   ke dalamnya bersama `agentpulse.db-wal`, `agentpulse.db-shm` dan
   `agentpulse.db-journal` jika fail tersebut wujud.
   Sebelum mengemas kini, bandingkan nama dan saiz setiap fail salinan dengan fail asal.

Untuk kembali ke versi terdahulu, hentikan semua salinan AgentPulse dan biarkan
aplikasi tertutup. Pindahkan `agentpulse.db` yang dinaik taraf bersama semua
fail iringan di atas ke **folder lain**. Untuk sandaran automatik, salin hanya
fail sandaran pilihan anda ke direktori data dan namakan salinan itu
`agentpulse.db`. Simpan sandaran asal. Untuk sandaran manual, salin semula
keseluruhan set dengan nama fail asal. Jangan campurkan set sandaran.
Pasang semula dan buka versi yang digunakan sebelum naik taraf. Rekod
selepas waktu sandaran mungkin hilang.

Untuk sandaran 0.0.19, muat turun DMG atau ZIP daripada
[keluaran AgentPulse 0.0.19](https://github.com/chengboonrong/agentpulse/releases/tag/v0.0.19).
Skrip pemasangan dan Homebrew Cask tidak membenarkan anda memilih versi lama.

**Selepas gangguan**, tutup semua salinan dan tunggu penyegerakan selesai.
Dalam Finder, tekan **Command-Shift-.** untuk memaparkan item tersembunyi.
Setelah memastikan sejarah masih ada, padam hanya folder sementara
`.agentpulse-<id>.tmp` yang ditinggalkan di sebelahnya, termasuk `copy.db` dan
fail iringannya. Versi pratonton lama mungkin meninggalkan fail dengan nama
sementara yang sama serta akhiran `-journal`, `-wal` atau `-shm`. ID terdiri
daripada 24 aksara perenambelasan. Jangan padam pangkalan data aktif, fail
iringannya atau sandaran lengkap `agentpulse-schema-…`. Jika ragu, simpan fail.

### Memulihkan anggaran kos yang tiada

Apabila dibuka, AgentPulse cuba mengisi anggaran yang tiada tanpa mengubah caj
yang direkodkan, termasuk sifar. Respons lama Claude Code dan Codex memerlukan
rekod yang sepadan dalam transkrip yang pernah dijejaki. Jika pangkalan data
dikunci, pemulihan boleh terhenti tanpa kehilangan data yang disimpan. Tiada
percubaan semula secara automatik dalam sesi itu. Setelah kunci dilepaskan,
keluar dan buka semula AgentPulse. AgentPulse mungkin melangkau subfolder yang
tidak boleh diakses tanpa memaparkan mesej. Pulihkan akses folder sebelum
membuka semula aplikasi. Lihat [batasan yang diketahui](docs/telemetry-spec.md#known-pricing-and-recovery-limits).

Fail `pricing.toml` tersuai dalam direktori data menggantikan seluruh jadual
terbina dalam. Semak fail sebelum membuka aplikasi buat kali pertama. Jika fail
itu sah, kadar yang tiada tidak akan ditambah secara automatik. Jika fail
tidak sah, AgentPulse memaparkan ralat dan menggunakan kadar terbina dalam.
Membetulkan fail kemudian tidak akan mengubah anggaran yang disimpan semasa
pemulihan.

Jadual 0.0.19 tidak menyenaraikan Claude Opus 5.6, Claude Sonnet 5.6,
GPT-6.2 Sol, GPT-6.2 Astra dan GPT-6.3 Astra. Salin entri `[[model]]` lengkap bagi
setiap model yang tiada, termasuk bahagian `[model.long_context]` jika ada, daripada
[jadual terbina dalam](crates/agentpulse-cost/pricing.toml). Untuk setiap model GPT
sedia ada, tambahkan kadar `cache_write_30m` yang sepadan pada entri model dan
bahagian konteks panjangnya jika ada. Tanpa kadar itu, kos respons Codex yang
menulis data ke cache tidak dapat dianggarkan. Simpan fail, kemudian keluar dan
buka semula AgentPulse.

### Homebrew

```sh
brew install --cask chengboonrong/tap/agentpulse
```

Gunakan `brew upgrade --cask chengboonrong/tap/agentpulse` untuk kemas kini yang diuruskan Homebrew.
Jika anda memasang daripada tap asal, terus gunakan `brew upgrade --cask chengboonrong/agentpulse/agentpulse`.

### Shell

```sh
curl -fsSLo install-agentpulse.sh https://raw.githubusercontent.com/chengboonrong/agentpulse/main/scripts/install.sh &&
  sh install-agentpulse.sh
```

Skrip ini mengesahkan keluaran dan memasangnya di `/Applications`. Untuk memasang bagi akaun anda sahaja, jalankan
`sh install-agentpulse.sh "$HOME/Applications"` sebagai ganti. Pemasang akan berhenti jika AgentPulse sudah wujud dalam direktori pilihan.
Gunakan perintah kemas kini dalam aplikasi bagi pemasangan shell sedia ada.

## Bina daripada sumber

Pasang [Rust stabil](https://rustup.rs/), [Xcode 26 atau lebih baharu](https://developer.apple.com/xcode/) dan XcodeGen.
Pilih pemasangan penuh Xcode dan lengkapkan persediaan pelancaran pertamanya. Pasang
[Metal Toolchain](https://developer.apple.com/documentation/Xcode/downloading-and-installing-additional-xcode-components)
daripada tetapan Components Xcode jika tiada.

```sh
brew install xcodegen
git clone https://github.com/chengboonrong/agentpulse.git
cd agentpulse
scripts/bundle.sh --local
open target/bundle/AgentPulse.app
```

Ini membina pakej aplikasi bersama widget dan jambatan Swift, menggunakan tandatangan ad hoc untuk kegunaan pada Mac anda.
Lihat [macos/README.md](macos/README.md) untuk binaan pembangunan bertandatangan sijil dan keluaran yang disahkan.

Binaan pertama memuat turun GPUI daripada repositori Zed pada komit yang ditetapkan dan mengambil masa beberapa minit.

Untuk pembangunan, anda juga boleh menjalankan aplikasi Rust secara terus tanpa komponen Swift yang dibundel.

```sh
cargo run --release -p agentpulse-app             # tetingkap aplikasi
cargo run --release -p agentpulse-app -- --dump    # satu petikan sebagai JSON
cargo run --release -p agentpulse-app -- --bench   # ukur overhed pengumpul selama 20 s
cargo test --workspace
```

## Konfigurasi

| Tetapan | Cara |
|---|---|
| Direktori data | `AGENTPULSE_DATA_DIR` (lalai `~/Library/Application Support/AgentPulse`) |
| Direktori Claude Code | `CLAUDE_CONFIG_DIR` (lalai `~/.claude`) |
| Direktori Codex | `CODEX_HOME` (lalai `~/.codex`) |
| Storan OpenCode | `XDG_DATA_HOME` (lalai `~/.local/share`), kemudian `opencode/opencode.db` |
| Direktori Grok CLI | `GROK_HOME` (lalai `~/.grok`) |
| Direktori Qwen Code | `QWEN_RUNTIME_DIR` (lalai `~/.qwen`) |
| Direktori Gemini CLI | `GEMINI_CLI_HOME`, kemudian `.gemini` (lalai `~/.gemini`) |
| Harga | Fail `pricing.toml` yang sah dalam direktori data menggantikan seluruh [jadual terbina dalam](crates/agentpulse-cost/pricing.toml). Jika fail tidak sah, kadar terbina dalam digunakan. Pembetulan kemudian tidak mengubah anggaran yang disimpan semasa pemulihan. Selepas menyuntingnya, keluar dan buka semula AgentPulse. |
| Animasi hidup/mati | `AGENTPULSE_ANIMATION=on` atau `off` mengatasi tetapan **Mainkan animasi**. Untuk animasi pada bar menu dan Touch Bar, hidupkan juga **Animasikan kucing di bar menu**. Kurangkan Pergerakan dalam macOS menghentikan semua animasi kucing. |
| Kelajuan animasi | Skrin Tetapan. `AGENTPULSE_ANIMATION_SPEED=1.5` (0.25 hingga 3) mengatasinya |
| Tahap log | `AGENTPULSE_LOG=debug` |
| Corak bulu kucing | Di bawah **Penampilan → Kucing ejen**, pilih ejen, corak bulu dan warna mata. Pilihan disimpan ke `settings.json` |

### Had pelan Claude Code

Claude Code tidak menulis penggunaan pelan 5 jam dan mingguannya ke cakera. Ia hanya menyerahkannya kepada
[perintah baris status](https://code.claude.com/docs/en/statusline), dan hanya pada pelan Pro, Max dan Ultra.
AgentPulse tidak mengubah tetapan Claude Code anda. Untuk memaparkan had ini, tetapkan `statusLine` sendiri dalam
`settings.json` Claude Code (di `~/.claude`, melainkan anda menetapkan `CLAUDE_CONFIG_DIR`):

```json
"statusLine": {
  "type": "command",
  "command": "p=$(cat); case $p in *'\"rate_limits\"'*) f=\"${CLAUDE_CONFIG_DIR:-$HOME/.claude}/agentpulse-rate-limits.json\"; printf %s \"$p\" > \"$f.$$\" && mv \"$f.$$\" \"$f\";; esac; printf %s \"$p\" | { YOUR_STATUS_LINE; }"
}
```

Gantikan `YOUR_STATUS_LINE` dengan nilai `statusLine.command` semasa anda, ditampal tepat seperti yang muncul dalam `settings.json`.
Jika tiada, padamkan `; printf %s \"$p\" | { YOUR_STATUS_LINE; }`. Perintah ini menyimpan data baris status Claude Code ke
`agentpulse-rate-limits.json`, kemudian meneruskannya tanpa perubahan. AgentPulse tidak pernah menghantar fail ini keluar dari Mac anda.
Ia mengandungi metadata sesi seperti model, direktori kerja dan kos. Ia boleh mengandungi tajuk sesi: nama yang anda tetapkan, atau tajuk yang dijana oleh
Claude Code, seperti ringkasan pendek prom pertama anda. AgentPulse hanya menggunakan `rate_limits`. Bacaan adalah seterkini
kemas kini baris status terakhir Claude Code. Untuk berhenti, pulihkan `statusLine` lama anda, padam fail tersebut, dan buka semula AgentPulse.

## Dokumentasi

- [docs/repository-audit.md](docs/repository-audit.md): perkara yang dipelajari daripada projek berkaitan dan GPUI.
- [docs/architecture.md](docs/architecture.md): crate, aliran data dan keputusan reka bentuk.
- [docs/telemetry-spec.md](docs/telemetry-spec.md): perkara yang dibaca, cara setiap angka diterbitkan dan tahap kepastiannya.
- [docs/roadmap.md](docs/roadmap.md): status dan langkah seterusnya.

## Lesen

Dilesenkan di bawah mana-mana antara [Apache License, Version 2.0](LICENSE-APACHE) atau [MIT license](LICENSE-MIT), mengikut pilihan anda.
