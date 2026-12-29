<!-- readme-language-menu:start -->
<div align="right">
<p>
<img src="../../readme/language.svg" width="18" height="18" alt="Dil"> <a href="../../../README.md" lang="zh-CN" hreflang="zh-CN">简体中文</a> · <a href="../zh-TW/README.md" lang="zh-TW" hreflang="zh-TW">繁體中文</a> · <a href="../en/README.md" lang="en" hreflang="en">English</a> · <a href="../de/README.md" lang="de" hreflang="de">Deutsch</a> · <a href="../fr/README.md" lang="fr" hreflang="fr">Français</a> · <a href="../ja/README.md" lang="ja" hreflang="ja">日本語</a> · <a href="../ko/README.md" lang="ko" hreflang="ko">한국어</a> · <a href="../hi/README.md" lang="hi" hreflang="hi">हिन्दी</a> · <a href="../th/README.md" lang="th" hreflang="th">ไทย</a> · <a href="../id/README.md" lang="id" hreflang="id">Bahasa Indonesia</a> · <a href="../ar/README.md" lang="ar" hreflang="ar">العربية</a> · <a href="../es/README.md" lang="es" hreflang="es">Español</a> · <a href="../it/README.md" lang="it" hreflang="it">Italiano</a> · <a href="../pt/README.md" lang="pt" hreflang="pt">Português</a> · <a href="../ru/README.md" lang="ru" hreflang="ru">Русский</a> · <a href="../tr/README.md" lang="tr" hreflang="tr"><strong>Türkçe ✓</strong></a> · <a href="../vi/README.md" lang="vi" hreflang="vi">Tiếng Việt</a>
</p>
</div>
<!-- readme-language-menu:end -->

<p align="center">
  <img src="../../../assets/readme/citizenchain.png" width="104" alt="CitizenChain işareti">
</p>

# Vatandaş Zinciri · CitizenChain

**vatandaşlar yönetime katılıyor, kurallar protokoller tarafından uygulanıyor ve bağımsız ulusal zincirler arasında doğrulanabilir varlık birlikte çalışabilirliği sağlanıyor.**

CitizenChain, vatandaşlık, dijital para birimi ve kamu yönetimine odaklanan açık kaynaklı egemen bir blokzincir projesidir. Kişisel ve kurumsal kimlikleri, iş izinlerini, teklif oylaması, varlık ihraç ve ticaret kurallarını zincir içi protokollere yazar ve düğümler ile kurumsal çalışma tezgahları aracılığıyla pratik işlem kanalları sağlar.

"Vatandaşlar ülkeyi inşa eder ve vatandaşlar ülkeyi yönetir" kavramına dayanan Çin Zinciri teknik incelemesi, Çin Ulusunun özgür ve demokratik Federal Cumhuriyeti'ni inşa etme hedefini önermektedir. Ülkeler kendi CitizenChain'lerini bağımsız olarak çatallayabilir, koruyabilir ve yayınlayabilir, idari alanları, kurumları, oylamayı, para birimini ve ücret kurallarını kendi ulusal sistemlerine göre belirleyebilir ve diğer ulusal zincirleri uyumlu protokoller aracılığıyla birbirine bağlayabilir.

[Başlayın](#start)'yi kullanmaya başlar · [Düğümleri dağıtın](#deploy) düğümünü dağıtır · [Ulusal CitizenChain kurmak](#national) · [Teknik mimari](#architecture) · [Belge navigasyonu](#docs)

> Bu README, mevcut deponun kaynak kodu yeteneklerini tanıtır. Gerçek kullanılabilir hizmetler, kurulum paketine, çalışan çalışma zamanına, destekleyen cüzdan sürümüne ve zincir üzerindeki aktivasyon durumuna bağlıdır. Düğüm yazılımının yayınlanması ve zincir üzerindeki protokollerin yükseltilmesi ayrı ayrı gerçekleştirilir.

![OnState düğümler aracılığıyla işleri yürütür, düğümler ağ ve doğrulamayı yönetir, çalışma zamanları zincir içi kuralları çalıştırır; Destekleyen mobil uygulama, soğuk cüzdan ve SDK her biri bağımsızdır](architecture.svg)

## Amacınızla başlayın

| ne yapmak istiyorsun | nereden başlamalı |
|---|---|
| Cüzdanınızı kullanın, aktarın, varlıkları kontrol edin ve ticaret yapın | [Kurulum düğümünü indirin ve başlayın](#start)'yi kullanmaya başlayın; mobil terminal için ayrıca bkz. [CitizenApp](https://github.com/crcfrcn/citizenapp) |
| Ağ senkronizasyonu, geçmiş koruma veya madencilik süreçlerine katılın | [Bir düğüm çalıştırın](#deploy) düğümünü çalıştırır |
| Kayıt, organizasyon, pozisyonlar veya teklif işlerini yönetin | [Girin OnState](#onstate)'ye girer |
| Ülkenin CitizenChain yayınlayın ve kullanın | [Ulusal zincir dağıtım süreci](#national) |
| Felsefeyi, para sistemini ve yönetişim kurallarını anlamak | [Beyaz kitabı okuyun](../../../CitizenChainWhitepaper.md) |
| Düğümler, zincir üstü modüller veya kurumsal işletmeler geliştirin | [Mimariyi ve kaynak kod bölümünü görüntüle](#architecture) |

## CitizenChain Başarılacaklar

| Amaç | Bunu nasıl başarırsınız |
|---|---|
| Vatandaşlara doğrulanabilir zincir içi kimlikler sağlamak | Kişileri ve kurumları tanımlamak ve kimlik nitelikleri ile imza hesapları arasındaki bağlayıcı ilişkiyi sürdürmek için CID'yi kullanın. |
| Kamu kararları açık kurallara göre alınsın | Paylaşılan oy motoru, öneriler, nitelikler, nüfus anlık görüntüleri, oy sayımı ve aşama ilerlemesini yönetmenin yanı sıra iş modülü yürütme ve onaylanmış konuları da yönetir |
| Kurumların net yetki sınırlarına sahip olmasına izin vermek | Kurum, pozisyon, geçerli pozisyon ve mevcut imza hesabı bazında yetkileri belirleyin ve sırasıyla kamu kurumlarının, özel kurumların ve kişilerin çoklu imzalarını yönetin. |
| Döviz ihracı ile fon işlemlerinin uzlaştırılabilir olmasını sağlamak | Çalışma zamanı ihraç, imha, ücretler, rezervler ve transfer kurallarını yürütür ve kullanıcılar zincirdeki sonuçları sorgular |
| Her ülkenin bağımsızlığını koruyun ve varlıkların birlikte çalışabilirliğini sağlayın | Her ülkenin bağımsız defterleri ve yönetişimi vardır; CC58 kaydı, kesinlik kanıtları ve durum kanıtları aracılığıyla zincirler arası varlık mesajlarını doğrular |
| Kimlik bilgilerini ve hesap özel anahtarlarını koruyun | Kayıt sistemi, tam gerçek isim dosyalarını tutar ve zincirdeki gerekli kimlik durumunu kaydeder; Özel anahtarlar, ilgili imzalama cihazı tarafından yönetilir |

China Chain'in yerel para birimi, şu anda yuan cinsinden görüntülenen ve fen (1/100 yuan) cinsinden hesaplanan **GMB**'dir. Oluşturma, vatandaş, tam düğüm, il rezerv bankası ve çözüm çıkarma gibi yollar sırasıyla anlaşmaya tabidir; sistem, düzenleme ayrıntıları ve yönetim eşikleri [Beyaz kitap](../../../CitizenChainWhitepaper.md)'de bulunabilir. Diğer ulusal zincirler kendi para birimlerini ve sistemlerini kendi ulusal kurallarına göre belirliyorlar.

Her ulusal CitizenChain’in yerel ihraç mekanizmaları yalnızca kendi ülkesinin yerel para birimini çıkarır; kullanıcı tanımlı token ihracı sunmaz. Yabancı para birimlerinin zincirler arası temsilleri ve LP payları protokol muhasebesi olarak korunur. Ulusal para biriminin dış zincirlerde ihracı ve sözleşme yoluyla token ihracı kısıtlamaları ayrıca tasarlanacaktır.

<a id="start"></a>

## Başlama: indir, senkronize et, iş seç

### 1. Cihazınızla eşleşen düğüm paketini yükleyin

](https://github.com/crcfrcn/citizenchain/releases) [ resmi sürüm sayfasını açın, platform adı ve CPU mimarisine göre ekleri seçin. Düğüm kurulum paketi, düğüm programları, masaüstü uygulamaları ve OnState için gerekli bileşenleri içerir.

| Platform | CPU mimarisi | Ek bağlantıları serbest bırakın |
|---|---|---|
| macOS | Apple Silicon / ARM64 | `citizenchain-macOS-v*.zip` |
| Windows | x86-64 | `citizenchain-Windows-v*.exe` |
| LinuxARM | ARM64 | `citizenchain-LinuxARM-v*.deb` |
| LinuxAMD | x86-64 | `citizenchain-LinuxAMD-v*.deb` |

MacOS'ta sıkıştırmayı açtıktan sonra paketteki yükleyiciyi çalıştırın; yükleyiciyi Windows'ta çalıştırın; Linux kurulumu `.deb`'ye karşılık gelir. `WASM` sürümündeki `.wasm` dosyası, zincir içi çalışma zamanı teslimi için kullanılır. Günlük kullanım için lütfen yukarıdaki tablodan düğüm kurulum paketini seçin.

### 2. Düğümü başlatın ve senkronizasyonu bekleyin

CitizenChain açın ve **Ana Giriş → Başlangıç Düğümü**'da başlatmayı onaylayın. Bağlantı durumunu, blok yüksekliğini ve nihai onay yüksekliğini kontrol edin, ardından düğüm senkronizasyonunu bekleyin.

En üst ülke logosu, gerçek işletme zincirini yansıtır; Sağ üst köşedeki dil menüsü, arayüz dillerini değiştirmek için kullanılır. Çin zincirinin yazılımı, zincir kuralları ve yerel para birimi verileri CN ağına karşılık gelir.

### 3. Bir hesap seçin ve işi yönetin

| Masaüstü girişi | Ana işlemler |
|---|---|
| **Ana Sayfa** | Bir ticaret cüzdanı seçin, adres ve bakiyeyi görüntüleyin ve yerel zincir üzerinden yerel para transferleri gönderin |
| **Zincirler arası işlem** | Varlıkları alıcı zincir üzerinden transfer etmeyi veya mevcut holding zincirindeki aynı cüzdanla takas etmeyi seçin |
| **işlem kaydı** | Gönderim sonrası onay durumunu ve yürütme sonuçlarını görüntüleyin |
| **madencilik** | Madencilik durumunu ve düğüm hesaplama gücünü görüntüleyin ve gerektiğinde katılım yöntemlerini yapılandırın |
| **Ulusal Rezerv Komitesi/İl Rezerv Komitesi/İl Rezerv Bankası** | Yetkili personel, ilgili kurumların yönetim işlerini yürütür |
| **OnState** | Kurumsal iş platformunu başlatın ve açın |
| **** Seti | Düğüm modu, anahtarlar, ödül hesapları ve cihaz kimlik doğrulaması ile ilgili ayarları görüntüleyin |
| **Beyaz Kitap / Sivil Anayasa** | Proje felsefesini ve kamu kurallarını okuyun |

Soğuk hesaplar, **CitizenWallet (CitizenWallet) tarafından** imza isteklerini taramak, çevrimdışı incelemek ve imza döndürmek için cüzdan yönetiminde adresler ekleyebilir; Sıcak imza girişi, mevcut ekipman sertifikasyon sürecine göre yetkilendirilmiştir. Hesap oluşturma, içe aktarma ve imzalama yöntemleri, cüzdanın desteklediği işlevlere ve zincir üzerindeki imzalama aşamasına bağlıdır.

**Cüzdan oluşturma ve vatandaşlık alma ayrı ayrı ele alınır.** Vatandaş kaydı yetkili bir kayıt bürosu aracılığıyla tamamlanır; oy verme nitelikleri aynı zamanda kimlik geçerliliği, hesap bağlama, oylama kapsamı ve teklif anlık görüntüleri gibi kuralları da karşılamalıdır.

### 4. Nihai sonucu inceleyin, imzalayın ve görüntüleyin

Fon veya yönetim işlerini yönetirken zinciri, hesabı, alıcıyı, tutarı, ücretleri ve belirli işlemleri doğrulayın, ardından istenen imzayı tamamlayın. Gönderimden sonra, sonuçları işlem kaydı veya teklif sayfasında görüntüleyebilirsiniz; "Sunulmuş" işlemin sunulmuş olması ve fiili etkisinin zincir içi yürütme ve nihai onaya tabidir.

<a id="onstate"></a>

### Kurumsal personel: OnState

Düğüm **OnState → başlatma OnState**'da, sayfa girişi aracılığıyla sistem tarayıcısında çalışma tezgahını açın. İlk bağlantı için, güvenilir bir bağlantı kurmak üzere arayüz istemlerini izleyin, cüzdan QR kodunuzla giriş yapın ve ardından şu anda geçerli bir konuma sahip olduğunuz kuruluş ve pozisyonu seçin.

| Modül | Ana amaç |
|---|---|
| Kayıt | Vatandaş kaydı, elektronik pasaportlar, kurum kaydı, iş ve personel atamaları ile diğer hizmetler entegre edilmiştir |
| Yasama Yuanı | Hukuk kütüphanesi, yasama teklifleri, delege oyları ve aşamalı sonuçlar |
| Yargı Yuanı | İzinle açık organizasyon, pozisyon, personel ve hesap çalışma tezgahları ile iş portalları |
| Özel haklar kurumları | Kurumsal bilgiler, pozisyonlar, hesaplar ve zaten bağlı özel hizmetler |

Platform, işlevleri zincir üzerinde yetkilendirme ile açıyor. Tam gerçek isim dosyaları yerel olarak kayıt defterinde saklanır ve zincir üzerindeki değişiklikler cüzdanlar tarafından imzalanır ve Runtime tarafından doğrulanır. Detaylar için [OnState açıklaması](../../../CitizenChainOnState.md)

## Zincirler arası transferler ve cüzdan değişimleri

![Her ülke bağımsız CitizenChain sürdürür; CC58 kullanarak eşi bulur ve mesajlar ile kanıtlar aracılığıyla bağlantı kurar; Transferler ve değişimler ayrı ayrı gerçekleştirilir](national-networks.svg)

| | Zincirler arası transferler | Arayüzde "Zincirler Arası Değişim" |
|---|---|---|
| ne yapmak istiyorsun | Bir varlığı başka bir zincirdeki alıcı hesaba aktarma | Kendi elindeki bir para birimini başka bir para birimiyle değiştirmek |
| Örnek | 100 GMB Çin zinciri → başka bir ülke zincirinin ödeme cüzdanı | Şu anda GMB'yi o zincirde kabul edilen USD varlıklarıyla değiştiriyorum |
| Alınan varlıklar | Orijinal ihraç edilen varlığın kimliğini koruyun, 100 GMB hala GMB'dir | Farklı para birimleri elde edilir ve miktarlar havuz teklifleri ve imza limitleriyle belirlenir |
| İcra yeri | Zincir, alıcı zinciri ve gerekirse varlık ihraç zinciri başlatma | Zinciri şu anda tutan AMM fon havuzu, aynı imza hesabına çıktı veriyor |
| Konu | Uyumlu protokoller, tam kayıt, mevcut RPC, kesinlik ve durum kanıtı | Kabul edilen varlıklar, havuzlar, likidite, bakiyeler ve etkin miktar limitleri |

Zincirler arası aktarım: Sayfada alıcı zincir seçildikten sonra, düğümler **CC58'de zincirin RPC** tuşuna basarak gerekli kayıtları otomatik olarak hazırlar. Bir kullanıcı işlem imzalamayı tamamladıktan sonra, düğüm kanıt sunmaya, alındı onaylamaya ve ödeme yapmaya devam eder; Zincir düzenleme gerektiğinde, sadece bu zincirler birleştirilir. Kullanıcılar, ek aktarma programları çalıştırmadan mevcut imza ve sorgu arayüzleri üzerinden işlemleri tamamlar.

Reddedilen veya süresi dolduğunda alınmayan transferler, protokol tarafından doğrulanmış zincir içi kanıta göre iade edilecektir; Başarılı gönderim sonrası alınan gönderim ücretleri orijinal kurallara göre tutulur. Ağ kesintiye uğrarsa veya hedef zincir nihai onayı durdurursa, görev doğrulanabilir verileri beklemek zorundadır; yerel zamanlama iade kanıtının yerini alamaz. Düğümler işlemeye devam edebilir ve yeniden başlatıldıktan sonra yerel kalıcı günlük imzalanmış görevleri geri yükler.

Mevcut holding zincirinin likidite havuzu ve tekliflerini kullanarak işlem yapmak için alınan minimum tutarı veya maksimum çıkışı onaylamanız gerekir. Döviz hassasiyeti ve ücretler ilgili zincir ve varlığa göre okunur ve döviz kuru rezervlerle birlikte değişir.

<a id="deploy"></a>

## Bir düğüm çalıştırın

Mevcut ulusal zincirlere, o zincir tarafından yayınlanan düğüm paketlerini kullanarak bağlanın ve aynı dondurulmuş zincir ****. Yeni bir ulusal zincir oluşturmak için, [Bir sonraki bölüm evcil adaptasyon ve oluşum sürecini ele alıyor](#national) iç uyum ve oluşturma süreci tamamlanır.

### Masaüstü çalışma

Kurulum paketini indirin ve yerel çalıştırma sürecine girmek için ana sayfadaki düğümü başlatın; yerel RPC TLS bağlantısını masaüstünde hazırlayın. İlk senkronizasyon, zincir verilerinin indirilmesini ve doğrulanmasını gerektirir ve gereken süre, geçmiş ölçeğe, ağ ve disk koşullarına bağlıdır.

Ayarlarda iki düğüm modu bulunur. Seçim kaydedilir ve düğümün sonraki başlangıcında uygulanır.

- **Arşiv tam düğüm (canon, varsayılan)**: Kanonik zincirin tüm geçmişini korur ve terk edilmiş dalları siler.
- **Budanmış tam düğüm (pruned)**: Disk kullanımını azaltmak için son 64 kesinleşmiş bloğun verilerini korur.

Eksiksiz geçmiş durum kanıtları sağlayan birlikte çalışabilirlik hizmetleri arşiv tam düğümleri kullanmalıdır.

### Linux / Arayüz olmadan çalıştır

Öncelikle, ilgili mimarinin resmi `.deb` kurun ve ağın dondurulmuş zincir kuralları ile RPC TLS sertifikalarını hazırlayın. Komut satırı RPC, mutlak **yol PEM sertifika zinciri ve PKCS#8 DER özel anahtarı** gerektirir; Özel sertifika hazırlığı için, [Dağıtım Kontrol Listesi Bölüm 5](../../../CitizenChainDeployment.md#chapter-5).

Daha sonra bir arşiv senkronizasyon düğümü başlatın ve CPU ve GPU madenciliğini kapatın. Öncelikle üç `/absolute/path/...`'yi kendi mutlak dosya yollarınızla değiştirin ve veri dizininin mevcut kullanıcı tarafından yazılabilir olduğundan emin olun:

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

Bu örnekteki ülke dizini `$CC_BASE/citizenchain-cn/`. `--base-path` Ülke dizininin üst dizinini işaret eder; ülke kimliği zincir göstergesi tarafından belirlenir. Uzun vadede çalışırken, arka uç doğrulanmış başlangıç parametrelerini, ortamları ve çalışan kullanıcıları sistem hizmetlerine yazar ve servis yöneticisi çıkış ve yeniden başlatmayı denetler.

| Arayüz | Varsayılan örnek | Kullanım Alanları |
|---|---|---|
| P2P | `30333`, WSS iletimi | Düğüm keşfi, bloklar ve işlemlerin ağ yoluyla yayılması |
| Yerel RPC | `https://127.0.0.1:9944` | İstemci sorguları ve işlem gönderimleri düğümün TLS bağlantısı kullanılarak gerçekleştirilir |
| Harici HTTPS RPC | Ülke tarafından görevlendirildi ve kayıt altına alındı | Gerekli sorgu, düzeltme ve işlem gönderme yetenekleriyle uyumlu zincire sağlayın |
| OnState | Platform sayfasında görüntülenir | Tarayıcıda kurumsal iş girişi |

P2P ve RPC'nin her birinin kendi kullanımları vardır. Zincirler arası arka uç, her iki uçta çalışma zamanı doğrulaması ile doğrulanan CC58'e göre eş RPC'yi bulur; genel RPC'nin yöntem kapsamı, sertifikası ve erişim politikası dağıtım belgesine göre yapılandırılır.

Başlatıldıktan sonra, gerçek genesis hash, PeerId, senkronizasyon durumu ve nihai onay yüksekliği **** doğrulayın. PoW'a katılmak, madencilik iş parçacıklarını, ödül hesaplarını ve desteklenen GPU yapılandırmalarını gerektiğinde ayarlamanıza olanak tanır; GRANDPA üzerinde nihai oylamadan sorumlu kurumsal düğümler ayrıca yetkili anahtarlarını içe aktarmalı ve zincir içi randevular ile yetkili yapılandırmaları tamamlamalıdır. Ağa erişen sıradan düğümler otomatik olarak kurumsal oy hakkı kazanmaz.

<a id="national"></a>

## Ulusal CitizenChain kurmak

Çeşitli ülkelerden teknik ekipler bağımsız olarak kurulum paketlerini çatallar, geliştirir, inşa eder ve yayınlar. Bağımsız ulusal kuruluş, hesaplar, defterler ve sistemler korunurken paylaşılan ve uyumlu birlikte çalışabilirlik protokolleri.

1. **ulusal sistemi belirler.** İdari alanları, organizasyon türlerini, pozisyonları, pozisyonları, yetkileri, oylama eşiklerini, ihraç, imha ve oranları belirleyin ve ülkenin teknik incelemesini, anayasasını ve organizasyon platformu içeriğini hazırlayın.
2. **Ulusal kimliği seçin ve kodu uyarlayın.** Ülke koduna göre CC58 kayıt bilgilerini seçin; İş kurallarının, organizasyon rehberinin, platformun ve testlerin ulusal uyarlamasını kendi Çatalınızda tamamlayın.
3. **oluşturma işlemini oluşturur ve dondurur.** ülkenin ilk hesabını, yetkisini, genel anahtarını ve dengesini hazırlar, ülkenin zincir kurallarını oluşturur, oluşturma karmasını ve durum kökünü kontrol eder ve aynı `chains/citizenchain-xx.json`'yi tüm düğümlere dağıtır.
4. **dağıtım düğümü ve organizasyon platformu.** senkronizasyonu, kesinliği, imzayı ve kurumsal yetki kabulünü tamamlamak için bağımsız veri dizinlerini, ağ kimliklerini, bağlantı noktalarını ve sertifikaları kullanır.
5. **kayıt ve kabul birlikte çalışabilirliği.** Yerli zinciri ve RPC'yi CC58'e tamamen kaydedin, birlikte çalışabilen her zincirde fiilen çalışan çalışma zamanının uyumlu kayıt ve protokoller içerdiğini doğrulayın ve zincirler arası transferleri, sona erme üzerine geri ödemeleri ve gerekli düzenleme zinciri iletimini doğrulayın.
6. **bağımsız olarak yayımlanır ve bakımı yapılır.** ilgili kaynak kodunu, düğüm paketini, çalışma zamanını, zincir spesifikasyonunu ve kabul kaydını kaydeder ve sonraki yükseltmeleri ulusal yönetişim kurallarına göre yönetir.

Ülke kodu, kayıt kimliğinin seçilmesinden sorumludur; İdari bölümler, kurumlar, yetkiler ve para sistemleri ülke tarafından belirlenir. CC58 güncellemeleri ilgili yazılım ve çalışma zamanı teslimatıyla birlikte yürürlüğe girer; Mevcut zincirlere bağlanmak, protokolün tamamlanmasını ve kanıt kabulünü gerektirir. Zincir kayıt, teknolojiye erişimdir ve bir ülkenin resmi kimliği ile medeni hakları ulusal sisteme göre doğrulanır.

Tam değişiklik yolu, oluşturma üretimi, dağıtım komutları ve kabul adımları [CitizenChain dağıtım listesi](../../../CitizenChainDeployment.md) detaylandırılmıştır. Ayrılmış `crosschain-relay` CLI, bağımsız işlemler ve tanılamalar için kullanılabilir; Masaüstü transferleri için mevcut otomatik işleme yolu yukarıda açıklanmıştır.

<a id="architecture"></a>

## Teknik mimari ve kaynak kod iş bölümü

### Bu deponun dört ana bileşeni

| İçindekiler | Konu | Sorumluluklar ve başlıca teknolojiler |
|---|---|---|
| [`node/`](../../../node/) | Düğüm programı | Rust, libp2p, RocksDB; PoW bloğu oluşturma, GRANDPA kesinlik kablolaması, yapı koruması ve düğüm koruması; Tauri / React masaüstü |
| [`runtime/`](../../../runtime/) | Runtime Çalışma Süresi | Polkadot SDK / Frame temelinde olan WASM, kimlik, hesaplar, varlıklar, ihraç, kurumlar, oy kullanma, yasama ve yönetişim kurallarını uygular |
| [`onstate/`](../../../onstate/) | OnState Çin Hakkında | Rust/Axum, PostgreSQL, React; modüler organizasyonel çalışma tezgahı, oturum açma, işletme yönetimi ve yerel veri yönetimi |
| [`onapp/`](../../../onapp/) | Zincir üstü uygulamalar OnApp | Ortak barındırıcı, kişisel uygulama, özel kurumlar için çalışma alanı ve Tuyu iş modülleri |

PoW blokların oluşturulmasından, GRANDPA ise son onaydan sorumludur. Yerel hesap işlemleri, zincir üstü aşamaya göre imza kurallarını benimser: sr25519 ve ML-DSA-65, oluşum aşamasında desteklenir ve çalışma zamanında ML-DSA-65 kullanılır; cüzdanlar ve düğümler hedef zincirin aşama kurallarıyla eşleşmelidir.

Proje, hem Ethereum uyumlu işlemleri hem de RPC'yi entegre eder ve ilgili cüzdanlar, sözleşme araçları ve çağrı yöntemleri mevcut Çalışma Zamanının desteklediği yetenekleri doğrulamalıdır.

### Uygulamayı bulmaya devam edin

```text
citizenchain/
├── node/
│   ├── exchange/               # Zincirler arası transferler, takaslar ve işlem sonuçlarının sorgulanması
│   │   ├── transfer/           # Hedefli mesajlar, teslimat kanıtı, mutabakat ve iadeler
│   │   └── exchange/           # Aynı cüzdan borsası ve mevcut zincirdeki teklifler
│   ├── frontend/               # Düğüm masaüstü arayüzü
│   ├── guard/                  # Anayasa ve devlet muhafızlarını zincirleme
│   └── src/                    # Düğüm ana bilgisayarı, RPC, başlatma ve yaşam döngüsü
├── runtime/
│   ├── genesis/             # Paylaşım türleri, ülke profilleri, kimlik, ücretler ve daha fazlası için kurallar
│   ├── trade/crosschain/ # Transfer protokolleri, yukarı akış AMM levhalarıyla uyumludur
│   ├── vote/           # Paylaşılan oy verme motoru
│   ├── entity/                 # Kamu ve özel otorite kurumları
│   ├── governance/             # Anahtar yönetimi yükseltin, yok edin ve doğrulayın
│   └── issuance/               # Çeşitli dağıtım modülleri
├── onstate/                    # Platform Host ve Kurum İş Modülü
├── onapp/                      # Uygulama barındırıcısı, kişisel uygulama, özel kurumlar ve Tuyu modülleri
├── assets/                     # readme/ açıklama görselleri ve icons/ ürün simgeleri
├── chains/                     # Her ülke için zincir düzenleme belgeleri
├── crates/                     # Bu depo bileşenleri paylaşır
└── scripts/                    # Derleme, çalışma zamanı teslimatı ve kurumsal platform kaynak derleme
```

### Destekleyici ürünler

| Ürünler | Konumlandırma |
|---|---|
| [VatandaşUygulaması · Vatandaş](https://github.com/crcfrcn/citizenapp) | iOS / Android ağ bağlantılı hafif düğümler, sıcak cüzdanlar, kimlik ve oylama etkileşimi |
| [Vatandaş Cüzdanı · CitizenWallet](https://github.com/crcfrcn/citizenwallet) | iOS/Android çevrimdışı hesap yönetimi, inceleme ve imzalama |
| [CitizenSDK · Citizen yazılım paketi](https://github.com/crcfrcn/citizensdk) | Paylaşılan hesaplar, adresler, imzalar, hafif istemci ve QR kod tarama özellikleri |
| [VatandaşServe · CitizenServe](https://github.com/crcfrcn/citizenserve) | Mobil cihazlarda kullanılan bağımsız zincir dışı hizmetler |
| [CC58](../../../cc58/) | Ulusal zincir adı, adres ön eki, para birimi, hassasiyet, genesis kimliği ve RPC gibi kayıt verileri |

### Kaynaktan derle

Öncelikle, kaynak kodunu seçin ve kilit dosyasına commit yapın. Araç sürümleri ve platform matrisleri [`scripts/config.mjs`](../../../scripts/config.mjs) tabanlıdır. Yerel bağımlılıklar ve resmi derleme adımları için [GitHub Actions](../../../.github/workflows/)'a bakınız. Mevcut bildirimler Rust `1.97.1`, Node.js `25.2.1`, Protobuf `35.0`, PostgreSQL `19.0` kullanır; Masaüstü derlemeler ayrıca ilgili platformlar için derleyiciler, yerel Tauri bağımlılıkları ve paketleme araçları gerektirir.

Yapı giriş noktası şudur:

```sh
node scripts/build.mjs macos
node scripts/build.mjs windows
node scripts/build.mjs linux-arm
node scripts/build.mjs linux-amd
```

**Derleme ana makineniz ve CPU mimarinizle eşleşen bir seferde bir komut seçin.** Bunlar, bağımlılıklar yapılandırıldıktan sonraki derleme girişleridir. Yerel olmayan özel yapıların PostgreSQL dağıtım dizinini `CITIZENCHAIN_PG_DIST`, Protokol yolunu ve diğer ortamları ilgili iş akışına göre hazırlaması gerekir; Her platformda macOS resmi imzası, noter tasdiki ve yayın, iş akışı yapılandırmasını kullanır. Ürün `target/build/<平台>/artifact/` adresinde bulunmaktadır.

Tam kurulum paketi, betiklenmiş montaj düğümleri, ön uçlar, OnState modülleri ve çalışma zamanı kaynaklarından oluşur. Geliştirme ve test için özel komutlar için lütfen [Düğüm tanımı](../../../CitizenChainNode.md), [Çalışma zamanı açıklaması](../../../CitizenChainRuntime.md) ve bunların ilgili iş akışlarına bakın.

<a id="docs"></a>

## Belge navigasyonu

| Belge | İçeriği okuyun |
|---|---|
| [CitizenChain beyaz kitap](../../../CitizenChainWhitepaper.md) | Proje konsepti, egemen zincir tasarımı, para birimi ihracı, kimlik, yönetişim ve destekleyici ürünler |
| [CitizenChain dağıtım listesi](../../../CitizenChainDeployment.md) | Yerel Fork uyarlaması, oluşumu, düğümler, RPC, birlikte çalışabilirlik ve kabul |
| [Düğüm tanımı](../../../CitizenChainNode.md) | Düğümler, cüzdanlar, madencilik, kurumsal ve masaüstü işlevleri |
| [Çalışma zamanı açıklaması](../../../CitizenChainRuntime.md) | Zincir üzerindeki kimlik, varlıklar, kurumlar, oy kullanma ve kamu kuralları |
| [OnState açıklaması](../../../CitizenChainOnState.md) | Organizasyonel çalışma tezgahı, giriş, pozisyon ve iş işleme |

## Geliştirme ve lisanslama süreçlerine katılın

Sorunlar [Issues](https://github.com/crcfrcn/citizenchain/issues) aracılığıyla bildirilebilir ve iyileştirmeler Pull Request ile gönderilebilir. Hesaplar, izinler, oy kullanma, genesis, para birimi veya çapraz zincir protokolleriyle ilgili değişiklikler, ilgili dokümantasyon ve kabul ile senkronize edilmeli ve uyumlu bir kapsam sağlanmalıdır.

Bu depo kendi bağımsız koduna **MIT** kullanır. Üst akış bileşenleri, türev modifikasyonlar ve birleşik dağıtımlar, [LICENSE](../../../LICENSE), [Apache-2.0](../../../LICENSE-APACHE-2.0) ve [GPL-3.0](../../../LICENSE-GPL-3.0)'de ayrıntılı olarak belirtildiği gibi, ilgili geçerli şartlarını korur. Polkadot SDK ve tüm üst düzey açık kaynak projeleri sayesinde.

---

Bu çeviri makine çevirisi; Komutlar, yollar ve arayüz adları değişmeden kalır ve teknik anlamları Çince Basitleştirilmiş orijinaline dayanır. [简体中文](../../../README.md)
