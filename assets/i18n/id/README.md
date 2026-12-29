<!-- readme-language-menu:start -->
<div align="right">
<p>
<img src="../../readme/language.svg" width="18" height="18" alt="Bahasa"> <a href="../../../README.md" lang="zh-CN" hreflang="zh-CN">简体中文</a> · <a href="../zh-TW/README.md" lang="zh-TW" hreflang="zh-TW">繁體中文</a> · <a href="../en/README.md" lang="en" hreflang="en">English</a> · <a href="../de/README.md" lang="de" hreflang="de">Deutsch</a> · <a href="../fr/README.md" lang="fr" hreflang="fr">Français</a> · <a href="../ja/README.md" lang="ja" hreflang="ja">日本語</a> · <a href="../ko/README.md" lang="ko" hreflang="ko">한국어</a> · <a href="../hi/README.md" lang="hi" hreflang="hi">हिन्दी</a> · <a href="../th/README.md" lang="th" hreflang="th">ไทย</a> · <a href="../id/README.md" lang="id" hreflang="id"><strong>Bahasa Indonesia ✓</strong></a> · <a href="../ar/README.md" lang="ar" hreflang="ar">العربية</a> · <a href="../es/README.md" lang="es" hreflang="es">Español</a> · <a href="../it/README.md" lang="it" hreflang="it">Italiano</a> · <a href="../pt/README.md" lang="pt" hreflang="pt">Português</a> · <a href="../ru/README.md" lang="ru" hreflang="ru">Русский</a> · <a href="../tr/README.md" lang="tr" hreflang="tr">Türkçe</a> · <a href="../vi/README.md" lang="vi" hreflang="vi">Tiếng Việt</a>
</p>
</div>
<!-- readme-language-menu:end -->

<p align="center">
  <img src="../../../assets/readme/citizenchain.png" width="104" alt="Logo CitizenChain">
</p>

# CitizenChain

**warga negara berpartisipasi dalam tata kelola, peraturan diterapkan melalui protokol, dan interoperabilitas aset yang dapat diverifikasi dicapai antara rantai nasional yang independen.**

CitizenChain adalah proyek blockchain berdaulat sumber terbuka untuk kewarganegaraan, mata uang digital, dan tata kelola publik. Ini menulis identitas pribadi dan institusi, izin kerja, pemungutan suara proposal, penerbitan aset dan aturan transaksi ke dalam protokol on-chain, dan menyediakan pintu masuk pemrosesan aktual melalui node dan meja kerja institusional.

Berdasarkan konsep "warga negara membangun negara dan warga negara mengatur negara", buku putih China Chain mengusulkan tujuan membangun Republik Federal Bangsa Tiongkok yang bebas dan demokratis. Negara-negara dapat secara mandiri membagi, mengelola, dan menerbitkan CitizenChain mereka sendiri, menetapkan wilayah administratif, lembaga, pemungutan suara, aturan mata uang dan biaya sesuai dengan sistem nasional mereka sendiri, dan menghubungkan rantai nasional lainnya melalui protokol yang kompatibel.

[Mulailah](#start) · [Sebarkan node](#deploy) · [Buat negara Anda sendiri CitizenChain](#national) · [Arsitektur teknis](#architecture) · [Navigasi dokumen](#docs)

> README ini memperkenalkan kemampuan kode sumber gudang saat ini. Layanan aktual yang tersedia bergantung pada paket instalasi, Runtime yang berjalan, versi dompet yang mendukung, dan status aktivasi on-chain. Pelepasan perangkat lunak node dan peningkatan protokol on-chain dilakukan secara terpisah.

![OnState menangani bisnis melalui node, node menangani jaringan dan verifikasi, serta runtime menjalankan aturan on-chain; Aplikasi mobile yang mendukung, cold wallet, dan SDK masing-masing independen](architecture.svg)

## Mulailah dengan tujuan Anda

| apa yang ingin kamu lakukan | di mana untuk memulai |
|---|---|
| Gunakan dompet Anda, transfer, periksa aset, dan berdagang | [Unduh node instalasi dan mulai](#start); untuk terminal seluler, lihat juga [CitizenApp](https://github.com/crcfrcn/citizenapp) |
| Berpartisipasi dalam sinkronisasi jaringan, menyimpan riwayat atau penambangan | [Jalankan sebuah simpul](#deploy) |
| Menangani pendaftaran, organisasi, posisi atau proposal bisnis | [Masuklah OnState](#onstate) |
| Menerbitkan dan menerapkan CitizenChain negara tersebut | [Proses penerapan rantai nasional](#national) |
| Memahami filosofi, sistem moneter dan aturan tata kelola | [Baca white paper](../../../CitizenChainWhitepaper.md) |
| Kembangkan node, modul on-chain, atau bisnis institusional | [Lihat arsitektur dan pembagian kode sumber](#architecture) |

## Apa yang ingin dicapai CitizenChain?

| sasaran | Bagaimana mencapainya |
|---|---|
| Berikan warga negara identitas on-chain yang dapat diverifikasi | Gunakan CID untuk mengidentifikasi orang dan institusi dan menjaga hubungan yang mengikat antara kualifikasi identitas dan akun tanda tangan. |
| Biarkan keputusan publik dilaksanakan berdasarkan aturan terbuka | Mesin pemungutan suara bersama menangani proposal, kualifikasi, gambaran populasi, penghitungan suara dan kemajuan tahapan, dan modul bisnis menjalankan semuanya setelah lolos. |
| Biarkan organisasi memiliki batasan otorisasi yang jelas | Menentukan kewenangan berdasarkan lembaga, kedudukan, kedudukan sah dan rekening tanda tangan saat ini, serta mengelola banyak tanda tangan masing-masing lembaga publik, lembaga swasta, dan perorangan. |
| Membuat penerbitan mata uang dan operasi pendanaan dapat diverifikasi | Runtime mengeksekusi aturan penerbitan, pemusnahan, biaya, cadangan, dan transfer, dan pengguna menanyakan hasilnya pada rantai |
| Mempertahankan independensi masing-masing negara dan mencapai interoperabilitas aset | Setiap negara memiliki buku besar dan tata kelola independen, dan pesan aset lintas rantai diverifikasi melalui pendaftaran CC58, sertifikasi finalitas, dan sertifikasi status. |
| Lindungi informasi identitas dan kunci pribadi akun | Biro pendaftaran menyimpan file lengkap dengan nama asli dan mencatat status identitas yang diperlukan pada rantai; kunci pribadi dikelola oleh perangkat tanda tangan yang sesuai |

Mata uang lokal China Chain adalah **GMB**, yang saat ini ditampilkan dalam yuan dan dihitung dalam fen (1/100 yuan). Jalur seperti penciptaan, warga negara, simpul penuh, bank cadangan provinsi dan penerbitan resolusi diatur oleh perjanjian masing-masing; sistem, detail penerbitan, dan ambang batas tata kelola dapat ditemukan di buku putih [Kertas putih](../../../CitizenChainWhitepaper.md). Jaringan nasional lainnya menetapkan mata uang dan sistem mereka sendiri berdasarkan aturan nasional mereka sendiri.

Mekanisme penerbitan native setiap CitizenChain nasional hanya menerbitkan mata uang native negaranya sendiri, tanpa penerbitan token buatan pengguna. Representasi mata uang asing dan bagian LP tetap menjadi pencatatan protokol. Penerbitan mata uang nasional pada chain eksternal dan pembatasan penerbitan token melalui kontrak akan dirancang terpisah.

<a id="start"></a>

## Memulai: unduh, sinkronkan, pilih bisnis

### 1. Instal paket node yang cocok dengan perangkat Anda

Buka halaman rilis resmi [Halaman rilis resmi](https://github.com/crcfrcn/citizenchain/releases) dan pilih lampiran sesuai dengan nama platform dan arsitektur CPU. Paket instalasi node mencakup program node, terminal desktop dan komponen pendukung yang dibutuhkan oleh OnState.

| Peron | Arsitektur CPU | Lampiran posting |
|---|---|---|
| macOS | Apple Silicon / ARM64 | `citizenchain-macOS-v*.zip` |
| Windows | x86-64 | `citizenchain-Windows-v*.exe` |
| LinuxARM | ARM64 | `citizenchain-LinuxARM-v*.deb` |
| LinuxAMD | x86-64 | `citizenchain-LinuxAMD-v*.deb` |

Jalankan penginstal dalam paket setelah dekompresi di macOS; jalankan penginstal di Windows; instalasi Linux sesuai dengan `.deb`. File `.wasm` dalam rilis `WASM` digunakan untuk pengiriman runtime on-chain. Untuk penggunaan sehari-hari, silakan pilih paket instalasi node pada tabel di atas.

### 2. Mulai node dan tunggu sinkronisasi

Buka CitizenChain dan konfirmasi startup di halaman beranda **→ Mulai node**. Periksa status koneksi, tinggi blok dan tinggi konfirmasi akhir, dan tunggu sinkronisasi node.

Logo negara di bagian atas mencerminkan rantai berjalan yang sebenarnya; menu bahasa di pojok kanan atas digunakan untuk mengganti bahasa antarmuka. Perangkat lunak, peraturan rantai, dan informasi mata uang lokal China Chain sesuai dengan jaringan CN.

### 3. Pilih akun dan tangani bisnisnya

| portal desktop | Operasi utama |
|---|---|
| **Rumah** | Pilih dompet transaksi, lihat alamat dan saldo, dan kirim transfer mata uang lokal pada rantai ini |
| **Transaksi lintas rantai** | Pilih rantai penerima untuk menangani transfer aset, atau tangani pertukaran dompet yang sama di rantai induk saat ini. |
| Catatan transaksi **** | Periksa status konfirmasi dan hasil eksekusi setelah penyerahan |
| **menambang** | Periksa status penambangan dan daya komputasi node, dan konfigurasikan metode partisipasi sesuai kebutuhan |
| **Komite Cadangan Nasional/Komite Cadangan Provinsi/Bank Cadangan Provinsi** | Personel yang berwenang menangani layanan tata kelola organisasi terkait |
| **OnState** | Mulai dan buka platform bisnis institusi |
| **Tetapkan** | Lihat mode simpul, kunci, akun hadiah, dan pengaturan terkait autentikasi perangkat |
| Buku Putih **/ Konstitusi Sipil** | Baca filosofi proyek dan peraturan publik |

Akun dingin dapat menambahkan alamat dalam manajemen dompet, dan **CitizenWallet (CitizenWallet)** memindai permintaan tanda tangan, meninjaunya secara offline dan mengembalikan tanda tangan; pintu masuk tanda tangan panas diotorisasi sesuai dengan proses sertifikasi perangkat yang ada. Metode pembuatan akun, impor, dan tanda tangan tunduk pada fungsi yang didukung oleh dompet yang digunakan dan tahap tanda tangan on-chain.

**Membuat dompet dan memperoleh kewarganegaraan ditangani secara terpisah.** Pendaftaran warga negara diselesaikan melalui biro pendaftaran resmi; kualifikasi pemungutan suara juga harus memenuhi aturan seperti validitas identitas, pengikatan akun, cakupan pemungutan suara, dan cuplikan proposal.

### 4. Meninjau, menandatangani, dan melihat hasil akhir

Saat menangani dana atau bisnis manajemen, periksa rantai, rekening, penerima pembayaran, jumlah, biaya, dan tindakan spesifik, lalu ikuti petunjuk untuk menyelesaikan tanda tangan. Setelah penyerahan, periksa hasilnya pada catatan transaksi atau halaman proposal; "Dikirim" berarti transaksi telah dikirim, dan efektivitas sebenarnya bergantung pada eksekusi on-chain dan konfirmasi akhir.

<a id="onstate"></a>

### Staf institusi: Masukkan OnState

Pada node **OnState → mulai OnState**, klik entri halaman untuk membuka meja kerja di browser sistem. Saat menghubungkan untuk pertama kalinya, ikuti petunjuk antarmuka untuk menyelesaikan pengaturan koneksi tepercaya, gunakan dompet Anda untuk memindai kode QR untuk masuk, lalu pilih organisasi dan posisi di mana Anda memiliki posisi yang valid.

| modul | Tujuan utama |
|---|---|
| Registri | Pendaftaran warga negara, paspor elektronik, pendaftaran organisasi, penunjukan pekerjaan dan personel, dll. Telah terhubung ke bisnis |
| Legislatif Yuan | Perpustakaan hukum, usulan legislatif, pemungutan suara perwakilan dan hasil panggung |
| Yuan Yudisial | Meja kerja organisasi, jabatan, personel dan akun, serta pintu masuk bisnis dibuka sesuai izin |
| Institusi swasta | Informasi, posisi, akun, dan layanan eksklusif organisasi ini diakses |

Platform membuka fungsi sesuai dengan otorisasi pada rantai. File nama asli lengkap disimpan secara lokal di registri, dan hal-hal yang melibatkan perubahan pada rantai ditandatangani oleh dompet dan diverifikasi oleh Runtime. Untuk detailnya, lihat deskripsi [OnState penjelasan](../../../CitizenChainOnState.md).

## Transfer lintas rantai dan pertukaran dompet yang sama

![Setiap negara mempertahankan CitizenChain independen, menggunakan CC58 untuk menemukan peer dan terhubung melalui pesan serta bukti; Transfer dan pertukaran dilakukan secara terpisah](national-networks.svg)

| | Transfer lintas rantai | "Pertukaran lintas rantai" di antarmuka |
|---|---|---|
| apa yang ingin kamu lakukan | Transfer aset ke akun penerima di rantai lain | Tukarkan satu mata uang yang Anda miliki dengan mata uang lain |
| Contoh | 100 GMB jaringan Tiongkok → dompet pembayaran jaringan negara lain | Saya menggunakan GMB di rantai saat ini untuk menukar aset USD yang telah diterima di rantai tersebut. |
| Aset diterima | Pertahankan identitas aset asli yang diterbitkan, 100 GMB tetaplah GMB | Dapatkan mata uang yang berbeda, jumlahnya ditentukan oleh kuotasi dan batas tanda tangan di pool |
| Lokasi eksekusi | Rantai inisiasi, rantai penerimaan, melalui rantai penerbitan aset bila diperlukan | Kumpulan dana AMM dari rantai induk saat ini, dikeluarkan kembali ke rekening tanda tangan yang sama |
| Premis | Protokol yang kompatibel, registrasi penuh, RPC yang tersedia, sertifikat finalitas dan status | Aset yang diterima, kumpulan dana, likuiditas, saldo, dan batas kuantitas efektif |

Setelah memilih rantai penerima pada halaman untuk transfer lintas rantai, node secara otomatis menyiapkan registrasi yang diperlukan sesuai dengan RPC**rantai di**CC58. Setelah pengguna menyelesaikan tanda tangan transaksi, node terus mengirimkan sertifikat, mengkonfirmasi kedatangan dan menyelesaikan akun; hanya bergabung dengan rantai penerbitan ketika partisipasi dalam rantai penerbitan diperlukan. Pengguna menyelesaikan operasi melalui antarmuka tanda tangan dan kueri yang ada tanpa menjalankan program relai tambahan.

Untuk transfer yang ditolak atau tidak diterima setelah habis masa berlakunya, dana pokok akan dikembalikan sesuai dengan bukti on-chain yang diverifikasi oleh protokol; biaya pengiriman yang dikumpulkan setelah transmisi berhasil akan dipertahankan sesuai dengan aturan awal. Ketika jaringan terganggu atau rantai target menghentikan konfirmasi akhir, tugas masih perlu menunggu data yang dapat diverifikasi, dan waktu lokal tidak dapat menggantikan sertifikat pengembalian dana. Biarkan node tetap berjalan untuk melanjutkan pemrosesan, dan setelah memulai ulang, tugas yang ditandatangani akan dipulihkan dari log persisten lokal.

Untuk menukar, gunakan kumpulan modal dan kuotasi rantai induk saat ini, dan Anda perlu mengonfirmasi jumlah minimum yang diterima atau jumlah maksimum yang dibelanjakan. Keakuratan mata uang dan biaya dibaca sesuai dengan rantai dan aset yang sesuai, dan nilai tukar berubah sesuai cadangan.

<a id="deploy"></a>

## Jalankan sebuah simpul

Hubungkan ke rantai nasional yang ada, dan gunakan paket node yang diterbitkan oleh rantai ini untuk mendapatkan regulasi rantai beku yang sama **dengan**. Untuk membuat rantai nasional baru, selesaikan terlebih dahulu proses adaptasi dan penciptaan nasional ](#national) di bagian selanjutnya dari [.

### desktop dijalankan

Unduh paket instalasi dan mulai node di halaman beranda untuk masuk ke proses berjalan lokal; siapkan koneksi RPC TLS lokal di desktop. Sinkronisasi awal memerlukan pengunduhan dan verifikasi data rantai, dan waktu yang diperlukan bergantung pada skala historis, jaringan, dan kondisi disk.

Pengaturan menyediakan dua mode node. Pilihan disimpan dan berlaku saat node dimulai berikutnya.

- **Arsip node lengkap (canon, bawaan)**: Simpan seluruh riwayat kanonis dan hapus cabang yang ditinggalkan.
- **Node penuh dengan pemangkasan (pruned)**: Simpan data 64 blok final terbaru untuk mengurangi penggunaan disk.

Layanan interoperabilitas yang menyediakan bukti status historis lengkap harus menggunakan node penuh arsip.

### Linux / Jalankan tanpa antarmuka

Pertama-tama instal `.deb` resmi yang sesuai dengan arsitektur, dan siapkan kebijakan rantai beku dan sertifikat RPC TLS jaringan. RPC baris perintah memerlukan rantai sertifikat PEM dengan jalur absolut **dan kunci pribadi PKCS#8 DER**; untuk persiapan sertifikat tertentu, lihat Daftar Periksa Penerapan [Daftar Periksa Penerapan Bab 5](../../../CitizenChainDeployment.md#chapter-5).

Selanjutnya, mulai node sinkronisasi arsip dan matikan penambangan CPU dan GPU. Pertama-tama ganti ketiga `/absolute/path/...` dengan jalur file absolut Anda sendiri, dan pastikan bahwa direktori data dapat ditulis oleh pengguna saat ini:

```sh
export CC_BASE="$HOME/.local/share"
export CC_SPEC="/absolute/path/citizenchain-cn.json"
export CITIZENCHAIN_RPC_TLS_CERTIFICATE="/absolute/path/rpc-cert.pem"
export CITIZENCHAIN_RPC_TLS_PRIVATE_KEY="/absolute/path/rpc-key.der"

CITIZENCHAIN_HEADLESS=1 citizenchain \
  --chain "$CC_SPEC" \
  --base-path "$CC_BASE" \
  --name citizenchain-cn-node-1 \
  --mining-threads 0 \
  --no-gpu \
  --state-pruning archive \
  --blocks-pruning archive \
  --rpc-port 9944 \
  --rpc-methods Safe \
  --listen-addr /ip4/0.0.0.0/tcp/30333/wss
```

Direktori negara untuk contoh ini adalah `$CC_BASE/citizenchain-cn/`. `--base-path` menunjuk ke direktori induk dari direktori negara, dan ID negara ditentukan oleh aturan rantai. Saat berjalan di latar belakang untuk waktu yang lama, parameter startup yang terverifikasi, lingkungan, dan pengguna yang berjalan ditulis ke dalam layanan sistem, dan manajer layanan mengawasi keluar dan memulai ulang.

| antarmuka | Contoh bawaan | Tujuan |
|---|---|---|
| P2P | `30333`, transmisi WSS | Penemuan node, penyebaran jaringan blok dan transaksi |
| RPC asli | `https://127.0.0.1:9944` | Permintaan klien dan pengiriman transaksi, menggunakan koneksi TLS node |
| RPC HTTPS eksternal | Dikerahkan dan didaftarkan oleh negara | Memberikan kemampuan kueri, pembacaan bukti, dan pengiriman transaksi yang diperlukan ke rantai yang kompatibel |
| OnState | Ditampilkan oleh halaman platform | Portal bisnis institusi di browser |

P2P dan RPC masing-masing memiliki kegunaannya masing-masing. Backend lintas rantai menemukan RPC rekan menurut CC58, yang diverifikasi dengan verifikasi runtime di kedua ujungnya; cakupan metode, sertifikat, dan kebijakan akses RPC publik dikonfigurasikan sesuai dengan dokumen penerapan.

Periksa setelah startup**Hash asal aktual, PeerId, status sinkronisasi, dan tinggi konfirmasi akhir**. Berpartisipasi dalam PoW dapat menyesuaikan thread penambangan, akun hadiah, dan konfigurasi GPU yang didukung sesuai kebutuhan; simpul institusional yang bertanggung jawab atas pemungutan suara finalitas GRANDPA juga harus mengimpor kunci resminya dan menyelesaikan layanan on-chain dan konfigurasi otoritas. Node biasa yang terhubung ke jaringan tidak secara otomatis memperoleh kualifikasi pemungutan suara institusional.

<a id="national"></a>

## Buat negara Anda sendiri CitizenChain

Tim teknis di setiap negara secara mandiri membuat, mengembangkan, membangun, dan merilis paket instalasi. Berbagi protokol interoperabilitas yang kompatibel sambil menjaga independensi pembuatan, akun, buku besar, dan sistem di negara tersebut.

1. **menentukan sistem nasional.** Menetapkan wilayah administratif, jenis organisasi, posisi, posisi, otoritas, ambang batas pemungutan suara, penerbitan, pemusnahan dan tarif, serta menyiapkan buku putih negara, konstitusi, dan konten platform organisasi.
2. **Pilih identitas nasional dan sesuaikan kodenya.** Pilih informasi pendaftaran CC58 berdasarkan kode negara; selesaikan adaptasi nasional aturan bisnis, direktori organisasi, platform, dan pengujian di Fork Anda sendiri.
3. **menghasilkan dan membekukan kreasi.** menyiapkan akun awal negara, otoritas, kunci publik dan keseimbangan, menghasilkan aturan rantai negara, memeriksa hash pembuatan dan root negara, dan mendistribusikan `chains/citizenchain-xx.json` yang sama ke semua node.
4. Node penerapan dan platform organisasi **.** menggunakan direktori data independen, identitas jaringan, port dan sertifikat untuk menyelesaikan sinkronisasi, finalitas, tanda tangan, dan penerimaan otoritas institusional.
5. Pendaftaran **dan interoperabilitas penerimaan.** Daftarkan sepenuhnya rantai domestik dan RPC di CC58, konfirmasikan bahwa runtime yang benar-benar berjalan pada setiap rantai yang dapat dioperasikan mencakup registrasi dan protokol yang kompatibel, dan verifikasi transfer lintas rantai, pengembalian dana setelah kedaluwarsa, dan penerusan rantai penerbitan yang diperlukan.
6. **dirilis dan dipelihara secara independen.** menyimpan kode sumber yang sesuai, paket node, waktu proses, spesifikasi rantai, dan catatan penerimaan, serta menangani peningkatan selanjutnya sesuai dengan aturan tata kelola nasional.

Kode negara bertanggung jawab untuk memilih status pendaftaran; wilayah administratif, lembaga, kewenangan, dan sistem mata uang masih ditentukan oleh pelaksanaan nasional. Pembaruan CC58 berlaku dengan pengiriman perangkat lunak dan runtime yang sesuai; akses ke rantai yang ada memerlukan penyelesaian perjanjian dan bukti penerimaan. Pendaftaran berantai adalah akses teknis, dan identitas resmi negara serta hak-hak sipil dikonfirmasi menurut sistem nasional.

Untuk jalur modifikasi lengkap, pembuatan pembuatan, perintah penerapan, dan langkah-langkah penerimaan, lihat [CitizenChain daftar penerapan](../../../CitizenChainDeployment.md). CLI `crosschain-relay` yang dicadangkan dapat digunakan untuk pengoperasian, pemeliharaan, dan diagnosis independen; jalur pemrosesan otomatis transfer desktop saat ini ditunjukkan di atas.

<a id="architecture"></a>

## Arsitektur teknis dan pembagian kerja kode sumber

### Empat komponen utama repositori ini

| Direktori | Subyek | Tanggung jawab dan teknologi utama |
|---|---|---|
| [`node/`](../../../node/) | Program simpul Node | Karat, libp2p, RocksDB; Pembuatan blok PoW, pengkabelan finalitas GRANDPA, pelindung konstitusi dan pelindung simpul; Tauri / Bereaksi desktop |
| [`runtime/`](../../../runtime/) | Waktu Proses Runtime | Berdasarkan Polkadot SDK / FRAME, menggunakan WASM untuk menerapkan aturan identitas, akun, aset, penerbitan, institusi, pemungutan suara, undang-undang, dan tata kelola |
| [`onstate/`](../../../onstate/) | OnState Di Tiongkok | Karat/Axum, PostgreSQL, Bereaksi; meja kerja organisasi modular, login, manajemen bisnis, dan manajemen data lokal |
| [`onapp/`](../../../onapp/) | Aplikasi on-chain OnApp | Host bersama, aplikasi pribadi, ruang kerja untuk institusi swasta, dan modul bisnis Tuyu |

PoW bertanggung jawab untuk menghasilkan blok, dan GRANDPA bertanggung jawab untuk konfirmasi akhir. Transaksi akun asli mengadopsi aturan tanda tangan sesuai dengan tahap on-chain: sr25519 dan ML-DSA-65 didukung pada tahap awal, dan ML-DSA-65 digunakan pada saat runtime; dompet dan node harus sesuai dengan aturan tahapan rantai target.

Proyek ini juga terhubung dengan transaksi dan RPC yang kompatibel dengan Ethereum. Dompet, alat kontrak, dan metode panggilan yang relevan harus memeriksa kemampuan yang didukung oleh runtime saat ini.

### Terus memposisikan dan mencapai

```text
citizenchain/
├── node/
│   ├── exchange/               # Transfer lintas rantai, pertukaran, dan kueri hasil eksekusi
│   │   ├── transfer/           # Pesan yang ditargetkan, bukti pengiriman, penagihan, dan pengembalian uang
│   │   └── exchange/           # Pertukaran dompet yang sama dan kutipan dari rantai saat ini
│   ├── frontend/               # Antarmuka desktop simpul
│   ├── guard/                  # Konstitusi dan rantai penjaga negara
│   └── src/                    # Hosting node, RPC, startup, dan siklus hidup
├── runtime/
│   ├── genesis/             # Jenis berbagi, data negara, identitas, biaya dan aturan lainnya
│   ├── trade/crosschain/ # Protokol transfer dan adaptasi tipis AMM hulu
│   ├── vote/           # Mesin pemungutan suara bersama
│   ├── entity/                 # Institusi publik dan swasta
│   ├── governance/             # Tingkatkan, hancurkan, dan verifikasi manajemen kunci
│   └── issuance/               # Berbagai modul distribusi
├── onstate/                    # Host platform dan modul bisnis institusional
├── onapp/                      # Host aplikasi, aplikasi pribadi, institusi swasta, dan modul Tuyu
├── assets/                     # readme/ ilustrasi dan icons/ ikon produk
├── chains/                     # Dokumen peraturan rantai masing-masing negara
├── crates/                     # Komponen bersama di gudang ini
└── scripts/                    # Pembuatan, pengiriman runtime, dan perakitan sumber daya platform organisasi
```

### produk pendukung

| Produk | Penentuan posisi |
|---|---|
| [CitizenApp · Warga Negara](https://github.com/crcfrcn/citizenapp) | Node lampu jaringan iOS / Android, dompet panas, identitas dan interaksi pemungutan suara |
| [Dompet Warga · CitizenWallet](https://github.com/crcfrcn/citizenwallet) | Manajemen akun offline iOS / Android, peninjauan dan penandatanganan |
| [CitizenSDK · Paket perangkat lunak warga](https://github.com/crcfrcn/citizensdk) | Akun bersama, alamat, tanda tangan, klien ringan, dan kemampuan pemindaian kode QR |
| [Pelayanan Warga · CitizenServe](https://github.com/crcfrcn/citizenserve) | Layanan off-chain independen untuk terminal seluler |
| [CC58](../../../cc58/) | Nama rantai nasional, awalan alamat, mata uang, akurasi, identitas pembuatan, RPC, dan informasi pendaftaran lainnya |

### Bangun dari sumber

Pertama pilih kode sumber untuk mengirimkan dan menyimpan file kunci. Versi alat dan matriks platform didasarkan pada [`scripts/config.mjs`](../../../scripts/config.mjs). Untuk dependensi asli dan langkah-langkah pembangunan formal, lihat [GitHub Actions](../../../.github/workflows/). Deklarasi saat ini menggunakan Rust `1.97.1`, Node.js `25.2.1`, Protobuf `35.0`, dan PostgreSQL `19.0`; pembuatan desktop juga memerlukan kompiler platform yang sesuai, dependensi asli Tauri, dan alat pengemasan.

Entri build adalah:

```sh
node scripts/build.mjs macos
node scripts/build.mjs windows
node scripts/build.mjs linux-arm
node scripts/build.mjs linux-amd
```

**Pilih satu perintah pada satu waktu yang cocok dengan host build dan arsitektur CPU Anda.** Ini adalah entri build setelah mengonfigurasi dependensi. Build khusus non-asli perlu menyiapkan direktori distribusi PostgreSQL `CITIZENCHAIN_PG_DIST`, jalur Protoc, dan lingkungan lainnya sesuai dengan alur kerja yang sesuai; Tanda tangan formal macOS, notaris, dan rilis pada setiap platform menggunakan konfigurasi alur kerja. Produk terletak di `target/build/<平台>/artifact/`.

Paket instalasi lengkap terdiri dari skrip untuk merakit node, front-end, modul OnState, dan sumber daya yang berjalan. Untuk perintah khusus untuk pengembangan dan pengujian, Anda dapat terus melihat [Deskripsi node](../../../CitizenChainNode.md), [Deskripsi runtime](../../../CitizenChainRuntime.md) dan alur kerja yang sesuai.

<a id="docs"></a>

## Navigasi dokumen

| Dokumentasi | Baca konten |
|---|---|
| [CitizenChain white paper](../../../CitizenChainWhitepaper.md) | Konsep proyek, desain rantai kedaulatan, penerbitan mata uang, identitas, tata kelola dan produk pendukung |
| [CitizenChain daftar penerapan](../../../CitizenChainDeployment.md) | Adaptasi, pembuatan, node, RPC, interoperabilitas dan penerimaan National Fork |
| Deskripsi simpul [Deskripsi node](../../../CitizenChainNode.md) | Fungsi node, dompet, penambangan, institusi, dan desktop |
| [Deskripsi runtime](../../../CitizenChainRuntime.md) | Identitas on-chain, aset, institusi, pemungutan suara, dan aturan publik |
| [OnState penjelasan](../../../CitizenChainOnState.md) | Meja kerja organisasi, login, posisi dan proses bisnis |

## Berpartisipasi dalam pengembangan dan perizinan

Masalah dapat dilaporkan melalui [Issues](https://github.com/crcfrcn/citizenchain/issues) dan perbaikan dikirimkan melalui Permintaan Tarik. Perubahan yang melibatkan akun, izin, pemungutan suara, pembuatan, mata uang, atau protokol lintas rantai harus disinkronkan dengan dokumen dan penerimaan terkait, dan cakupan kompatibilitasnya harus diperjelas.

Kode independen **di gudang ini mengadopsi MIT**. Komponen hulu, modifikasi turunan, dan distribusi gabungan tetap mempertahankan ketentuan yang berlaku masing-masing, lihat [LICENSE](../../../LICENSE), [Apache-2.0](../../../LICENSE-APACHE-2.0) dan [GPL-3.0](../../../LICENSE-GPL-3.0). Berkat Polkadot SDK dan berbagai proyek sumber terbuka hulu.

---

Terjemahan ini adalah terjemahan mesin; perintah, jalur, dan nama antarmuka tetap sama, dan arti teknisnya tunduk pada teks asli Mandarin Sederhana. [简体中文](../../../README.md)
