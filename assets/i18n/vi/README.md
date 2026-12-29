<!-- readme-language-menu:start -->
<div align="right">
<p>
<img src="../../readme/language.svg" width="18" height="18" alt="Ngôn ngữ"> <a href="../../../README.md" lang="zh-CN" hreflang="zh-CN">简体中文</a> · <a href="../zh-TW/README.md" lang="zh-TW" hreflang="zh-TW">繁體中文</a> · <a href="../en/README.md" lang="en" hreflang="en">English</a> · <a href="../de/README.md" lang="de" hreflang="de">Deutsch</a> · <a href="../fr/README.md" lang="fr" hreflang="fr">Français</a> · <a href="../ja/README.md" lang="ja" hreflang="ja">日本語</a> · <a href="../ko/README.md" lang="ko" hreflang="ko">한국어</a> · <a href="../hi/README.md" lang="hi" hreflang="hi">हिन्दी</a> · <a href="../th/README.md" lang="th" hreflang="th">ไทย</a> · <a href="../id/README.md" lang="id" hreflang="id">Bahasa Indonesia</a> · <a href="../ar/README.md" lang="ar" hreflang="ar">العربية</a> · <a href="../es/README.md" lang="es" hreflang="es">Español</a> · <a href="../it/README.md" lang="it" hreflang="it">Italiano</a> · <a href="../pt/README.md" lang="pt" hreflang="pt">Português</a> · <a href="../ru/README.md" lang="ru" hreflang="ru">Русский</a> · <a href="../tr/README.md" lang="tr" hreflang="tr">Türkçe</a> · <a href="../vi/README.md" lang="vi" hreflang="vi"><strong>Tiếng Việt ✓</strong></a>
</p>
</div>
<!-- readme-language-menu:end -->

<p align="center">
  <img src="../../../assets/readme/citizenchain.png" width="104" alt="Logo CitizenChain">
</p>

# CitizenChain

Công dân **tham gia quản trị, các quy tắc được thực hiện theo giao thức và đạt được khả năng tương tác tài sản có thể kiểm chứng giữa các chuỗi quốc gia độc lập.**

CitizenChain là một dự án blockchain có chủ quyền nguồn mở dành cho quyền công dân, tiền kỹ thuật số và quản trị công. Nó ghi danh tính cá nhân và tổ chức, quyền làm việc, bỏ phiếu đề xuất, phát hành tài sản và quy tắc giao dịch vào giao thức trên chuỗi và cung cấp các lối vào xử lý thực tế thông qua các nút và bàn làm việc của tổ chức.

Dựa trên quan niệm “công dân xây dựng đất nước và công dân cai trị đất nước”, sách trắng Chuỗi Trung Quốc đề xuất mục tiêu xây dựng một nước Cộng hòa Liên bang Trung Hoa tự do và dân chủ. Các quốc gia có thể phân nhánh, duy trì và xuất bản CitizenChain của riêng mình một cách độc lập, thiết lập các khu vực hành chính, tổ chức, quy tắc bỏ phiếu, tiền tệ và phí theo hệ thống quốc gia của riêng họ và kết nối các chuỗi quốc gia khác thông qua các giao thức tương thích.

[Bắt đầu](#start) · [Triển khai các nút](#deploy) · [Tạo quốc gia của riêng bạn CitizenChain](#national) · [Kiến trúc kỹ thuật](#architecture) · [Điều hướng tài liệu](#docs)

> README này giới thiệu các khả năng mã nguồn của kho hiện tại. Các dịch vụ khả dụng thực tế phụ thuộc vào gói cài đặt, thời gian chạy, phiên bản ví hỗ trợ và trạng thái kích hoạt trên chuỗi. Việc phát hành phần mềm nút và nâng cấp các giao thức trên chuỗi được thực hiện riêng biệt.

![OnState xử lý công việc thông qua các nút, các nút xử lý mạng và xác minh, còn runtime thực thi các quy tắc trên chuỗi; Ứng dụng di động, ví lạnh và SDK hỗ trợ đều độc lập](architecture.svg)

## Bắt đầu với mục đích của bạn

| bạn muốn làm gì | bắt đầu từ đâu |
|---|---|
| Sử dụng ví của bạn, chuyển khoản, kiểm tra tài sản và giao dịch | [Tải nút cài đặt và bắt đầu](#start); đối với thiết bị đầu cuối di động, xem thêm [CitizenApp](https://github.com/crcfrcn/citizenapp) |
| Tham gia đồng bộ hóa mạng, lưu lịch sử hoặc khai thác | [Chạy một nút](#deploy) |
| Xử lý việc đăng ký, tổ chức, vị trí hoặc đề xuất kinh doanh | [Rồi OnState](#onstate) |
| Cấp và triển khai CitizenChain của quốc gia | [Quy trình triển khai chuỗi quốc gia](#national) |
| Hiểu triết lý, hệ thống tiền tệ và các quy tắc quản trị | [Đọc tài liệu chuyên sâu](../../../CitizenChainWhitepaper.md) |
| Phát triển các nút, mô-đun trên chuỗi hoặc hoạt động kinh doanh của tổ chức | [Xem kiến trúc và phân chia mã nguồn](#architecture) |

## CitizenChain muốn đạt được điều gì?

| mục tiêu | Làm thế nào để đạt được |
|---|---|
| Cung cấp cho công dân danh tính có thể xác minh được trên chuỗi | Sử dụng CID để xác định người và tổ chức, đồng thời duy trì mối quan hệ ràng buộc giữa tiêu chuẩn nhận dạng và tài khoản chữ ký. |
| Hãy để các quyết định công được thực hiện theo nguyên tắc mở | Công cụ bỏ phiếu được chia sẻ xử lý các đề xuất, tiêu chuẩn, ảnh chụp nhanh dân số, kiểm phiếu và thăng tiến giai đoạn, còn mô-đun kinh doanh thực hiện các vấn đề sau khi vượt qua |
| Để tổ chức có ranh giới ủy quyền rõ ràng | Xác định thẩm quyền dựa trên cơ quan, chức vụ, chức vụ hợp lệ và tài khoản chữ ký hiện tại và quản lý nhiều chữ ký của các tổ chức công, tổ chức tư nhân và cá nhân tương ứng. |
| Làm cho hoạt động phát hành và tài trợ tiền tệ có thể được kiểm chứng | Thời gian chạy thực thi các quy tắc phát hành, hủy, phí, dự trữ và chuyển nhượng, đồng thời người dùng truy vấn kết quả trên chuỗi |
| Giữ được sự độc lập của mỗi quốc gia và đạt được khả năng tương tác tài sản | Mỗi quốc gia có sổ cái độc lập và quản trị độc lập, đồng thời các thông tin tài sản xuyên chuỗi được xác minh thông qua đăng ký CC58, chứng nhận cuối cùng và chứng nhận trạng thái. |
| Bảo vệ thông tin nhận dạng và khóa riêng của tài khoản | Cơ quan đăng ký lưu giữ đầy đủ hồ sơ tên thật và hồ sơ trạng thái nhận dạng cần thiết trên chuỗi; khóa riêng được quản lý bởi thiết bị chữ ký tương ứng |

Đồng nội tệ của China Chain là **GMB**, hiện được hiển thị bằng đơn vị yuan và được tính bằng fen (1/100 đơn vị yuan). Các đường dẫn như tạo, công dân, nút đầy đủ, ngân hàng dự trữ cấp tỉnh và phát hành nghị quyết tương ứng được điều chỉnh bởi thỏa thuận; hệ thống, chi tiết phát hành và ngưỡng quản trị có thể được tìm thấy trong sách trắng [Báo cáo chuyên sâu](../../../CitizenChainWhitepaper.md). Các chuỗi quốc gia khác đặt tiền tệ và hệ thống của riêng họ theo quy định quốc gia của riêng họ.

Cơ chế phát hành gốc của mỗi CitizenChain quốc gia chỉ phát hành đồng tiền gốc của quốc gia đó, không cung cấp chức năng phát hành token do người dùng tự định nghĩa. Biểu diễn tiền tệ nước ngoài và phần sở hữu LP tiếp tục được dùng để hạch toán giao thức. Việc phát hành tiền quốc gia trên chuỗi bên ngoài và giới hạn phát hành token qua hợp đồng sẽ được thiết kế riêng.

<a id="start"></a>

## Bắt đầu: tải xuống, đồng bộ hóa, chọn doanh nghiệp

### 1. Cài đặt gói nút phù hợp với thiết bị của bạn

Mở trang phát hành chính thức [Trang phát hành chính thức](https://github.com/crcfrcn/citizenchain/releases) và chọn tệp đính kèm theo tên nền tảng và kiến trúc CPU. Gói cài đặt nút bao gồm chương trình nút, thiết bị đầu cuối máy tính để bàn và các thành phần hỗ trợ theo yêu cầu của OnState.

| Nền tảng | Kiến trúc CPU | Đăng đính kèm |
|---|---|---|
| macOS | Apple Silicon / ARM64 | `citizenchain-macOS-v*.zip` |
| Windows | x86-64 | `citizenchain-Windows-v*.exe` |
| LinuxARM | ARM64 | `citizenchain-LinuxARM-v*.deb` |
| LinuxAMD | x86-64 | `citizenchain-LinuxAMD-v*.deb` |

Chạy trình cài đặt trong gói sau khi giải nén trên macOS; chạy trình cài đặt trên Windows; cài đặt Linux tương ứng với `.deb`. Tệp `.wasm` trong bản phát hành `WASM` được sử dụng để phân phối thời gian chạy trên chuỗi. Để sử dụng hàng ngày, vui lòng chọn gói cài đặt nút trong bảng trên.

### 2. Khởi động nút và chờ đồng bộ hóa

Mở CitizenChain và xác nhận khởi động trong trang chủ **→ Nút bắt đầu**. Kiểm tra trạng thái kết nối, chiều cao khối và chiều cao xác nhận cuối cùng và chờ đồng bộ hóa nút.

Logo quốc gia ở trên cùng phản ánh chuỗi hoạt động thực tế; menu ngôn ngữ ở góc trên bên phải được sử dụng để chuyển đổi ngôn ngữ giao diện. Phần mềm, quy định chuỗi và thông tin nội tệ của China Chain tương ứng với mạng CN.

### 3. Chọn tài khoản và xử lý công việc

| cổng thông tin máy tính để bàn | Hoạt động chính |
|---|---|
| **Trang chủ** | Chọn ví giao dịch, xem địa chỉ và số dư, đồng thời gửi chuyển khoản bằng nội tệ trên chuỗi này |
| **Giao dịch chuỗi chéo** | Chọn chuỗi nhận để xử lý việc chuyển tài sản hoặc xử lý trao đổi ví tương tự trong chuỗi nắm giữ hiện tại. |
| Hồ sơ giao dịch **** | Kiểm tra trạng thái xác nhận và kết quả thực hiện sau khi gửi |
| Khai thác **** | Kiểm tra trạng thái khai thác và sức mạnh tính toán của nút cũng như định cấu hình phương thức tham gia nếu cần |
| **Ủy ban Dự trữ Quốc gia/Ủy ban Dự trữ Tỉnh/Ngân hàng Dự trữ Tỉnh** | Nhân viên có thẩm quyền xử lý các dịch vụ quản trị tổ chức tương ứng |
| **OnState** | Bắt đầu và mở nền tảng kinh doanh tổ chức |
| **Bộ** | Xem chế độ nút, khóa, tài khoản phần thưởng và cài đặt liên quan đến xác thực thiết bị |
| **Sách trắng / Hiến pháp dân sự** | Đọc triết lý dự án và các quy tắc công cộng |

Tài khoản lạnh có thể thêm địa chỉ trong quản lý ví và **CitizenWallet (CitizenWallet)** quét yêu cầu chữ ký, xem xét ngoại tuyến và trả lại chữ ký; lối vào chữ ký nóng được ủy quyền theo quy trình chứng nhận thiết bị hiện có. Phương thức tạo, nhập và chữ ký tài khoản phải tuân theo các chức năng được hỗ trợ bởi ví được sử dụng và giai đoạn chữ ký trên chuỗi.

**Việc tạo ví và lấy quyền công dân được xử lý riêng.** Đăng ký công dân được hoàn thành thông qua văn phòng đăng ký được ủy quyền; tư cách bỏ phiếu cũng phải đáp ứng các quy tắc như tính hợp lệ của danh tính, ràng buộc tài khoản, phạm vi bỏ phiếu và ảnh chụp nhanh đề xuất.

### 4. Xem xét, ký tên và xem kết quả cuối cùng

Khi xử lý tiền hoặc quản lý hoạt động kinh doanh, hãy kiểm tra chuỗi, tài khoản, người nhận thanh toán, số tiền, phí và hành động cụ thể, sau đó làm theo lời nhắc để hoàn thành chữ ký. Sau khi gửi, kiểm tra kết quả trên hồ sơ giao dịch hoặc trang đề xuất; "Đã gửi" có nghĩa là giao dịch đã được gửi và hiệu quả thực tế tùy thuộc vào việc thực hiện trên chuỗi và xác nhận cuối cùng.

<a id="onstate"></a>

### Nhân viên tổ chức: Nhập OnState

Trên nút **OnState → khởi động OnState**, nhấp vào mục nhập trang để mở bàn làm việc trong trình duyệt hệ thống. Khi kết nối lần đầu tiên, hãy làm theo lời nhắc trên giao diện để hoàn tất cài đặt kết nối đáng tin cậy, sử dụng ví của bạn để quét mã QR để đăng nhập, sau đó chọn tổ chức và vị trí mà bạn có vị trí hợp lệ.

| mô-đun | Mục đích chính |
|---|---|
| Đăng ký | Đăng ký công dân, hộ chiếu điện tử, đăng ký tổ chức, bổ nhiệm việc làm, nhân sự… đã được kết nối với doanh nghiệp |
| Lập pháp Yuan | Thư viện pháp luật, đề xuất lập pháp, biểu quyết đại diện và kết quả giai đoạn |
| nhân dân tệ tư pháp | Bàn làm việc về tổ chức, vị trí, nhân sự và tài khoản, cũng như các lối vào doanh nghiệp được mở theo giấy phép |
| Tổ chức tư nhân | Thông tin, chức vụ, tài khoản và các dịch vụ độc quyền được truy cập của tổ chức này |

Nền tảng mở các chức năng theo ủy quyền trên chuỗi. Tệp tên thật hoàn chỉnh được lưu trữ cục bộ trong sổ đăng ký và các vấn đề liên quan đến thay đổi trên chuỗi sẽ được ví ký và được xác minh bởi Runtime. Để biết chi tiết, hãy xem mô tả [OnState giải thích](../../../CitizenChainOnState.md).

## Chuyển chuỗi chéo và trao đổi cùng một ví

![Mỗi quốc gia duy trì CitizenChain độc lập, sử dụng CC58 để định vị và kết nối qua tin nhắn và bản chứng minh; Việc chuyển tiền và trao đổi được thực hiện riêng biệt](national-networks.svg)

| | Chuyển giao chuỗi chéo | "Trao đổi chuỗi chéo" trong giao diện |
|---|---|---|
| bạn muốn làm gì | Chuyển tài sản sang tài khoản nhận trên chuỗi khác | Đổi một loại tiền bạn nắm giữ lấy một loại tiền khác |
| Ví dụ | 100 GMB của chuỗi Trung Quốc → ví thanh toán của chuỗi quốc gia khác | Tôi sử dụng GMB trong chuỗi hiện tại để đổi lấy tài sản USD đã được chấp nhận trên chuỗi. |
| Tài sản nhận được | Giữ nguyên danh tính của tài sản phát hành ban đầu, 100 GMB vẫn là GMB | Nhận các loại tiền tệ khác nhau, số tiền được xác định bởi giới hạn báo giá và chữ ký trong nhóm |
| Vị trí thực hiện | Khởi tạo chuỗi, chuỗi nhận, thông qua chuỗi phát hành tài sản khi cần thiết | Nhóm quỹ AMM của chuỗi nắm giữ hiện tại, xuất trở lại cùng một tài khoản chữ ký |
| tiền đề | Các giao thức tương thích, đăng ký đầy đủ, RPC có sẵn, chứng chỉ cuối cùng và trạng thái | Tài sản được chấp nhận, nhóm quỹ, tính thanh khoản, số dư và giới hạn số lượng hiệu quả |

Sau khi chọn chuỗi nhận trên trang để chuyển chuỗi chéo, nút này sẽ tự động chuẩn bị đăng ký cần thiết theo RPC**của chuỗi trong**CC58. Sau khi người dùng hoàn thành chữ ký giao dịch, nút tiếp tục gửi chứng chỉ, xác nhận việc đến và giải quyết tài khoản; chỉ tham gia chuỗi phát hành khi có nhu cầu tham gia chuỗi phát hành. Người dùng hoàn thành thao tác thông qua giao diện chữ ký và truy vấn hiện có mà không cần chạy các chương trình chuyển tiếp bổ sung.

Đối với các giao dịch chuyển tiền bị từ chối hoặc không nhận được khi hết hạn, tiền gốc sẽ được hoàn trả theo bằng chứng trên chuỗi được xác minh bởi giao thức; Phí giao hàng thu được sau khi truyền thành công sẽ được giữ nguyên theo quy định ban đầu. Khi mạng bị gián đoạn hoặc chuỗi mục tiêu dừng xác nhận cuối cùng, tác vụ vẫn cần chờ dữ liệu có thể xác minh và thời gian địa phương không thể thay thế chứng chỉ hoàn tiền. Giữ cho nút chạy để tiếp tục xử lý và sau khi khởi động lại, các tác vụ đã ký sẽ được khôi phục từ nhật ký liên tục cục bộ.

Để trao đổi, hãy sử dụng nhóm vốn và báo giá của chuỗi nắm giữ hiện tại và bạn cần xác nhận số tiền tối thiểu nhận được hoặc số tiền chi tiêu tối đa. Độ chính xác và phí của tiền tệ được đọc theo chuỗi và tài sản tương ứng, đồng thời tỷ giá hối đoái thay đổi theo khoản dự trữ.

<a id="deploy"></a>

## Chạy một nút

Kết nối với chuỗi quốc gia hiện có và sử dụng gói nút do chuỗi này xuất bản để có cùng quy định về chuỗi đông lạnh **như**. Để tạo chuỗi quốc gia mới, trước tiên hãy hoàn thành quy trình tạo và điều chỉnh quốc gia ](#national) trong phần tiếp theo của [.

### chạy máy tính để bàn

Tải xuống gói cài đặt và khởi động nút trên trang chủ để vào quy trình chạy cục bộ; chuẩn bị kết nối RPC TLS cục bộ trên máy tính để bàn. Quá trình đồng bộ hóa ban đầu yêu cầu tải xuống và xác minh dữ liệu chuỗi và thời gian cần thiết tùy thuộc vào quy mô lịch sử, điều kiện mạng và ổ đĩa.

Phần cài đặt cung cấp hai chế độ nút. Lựa chọn được lưu và có hiệu lực ở lần khởi động nút tiếp theo.

- **Lưu trữ nút đầy đủ (canon, mặc định)**: Giữ toàn bộ lịch sử chuỗi chính và xóa các nhánh bị loại bỏ.
- **Nút đầy đủ có cắt tỉa (pruned)**: Giữ dữ liệu của 64 khối đã hoàn tất gần nhất để giảm dung lượng lưu trữ.

Dịch vụ liên thông cung cấp đầy đủ bằng chứng trạng thái lịch sử nên sử dụng nút đầy đủ lưu trữ.

### Linux/Chạy không có giao diện

Trước tiên, hãy cài đặt `.deb` chính thức tương ứng với kiến trúc và chuẩn bị chính sách chuỗi cố định và chứng chỉ RPC TLS của mạng. RPC dòng lệnh yêu cầu chuỗi chứng chỉ PEM với đường dẫn tuyệt đối là **và khóa riêng PKCS#8 DER**; để chuẩn bị chứng chỉ cụ thể, hãy xem Danh sách kiểm tra triển khai [Danh sách kiểm tra triển khai Chương 5](../../../CitizenChainDeployment.md#chapter-5).

Tiếp theo, khởi động nút đồng bộ hóa kho lưu trữ và tắt hoạt động khai thác CPU và GPU. Trước tiên, hãy thay thế ba `/absolute/path/...` bằng đường dẫn tệp tuyệt đối của riêng bạn và đảm bảo rằng người dùng hiện tại có thể ghi được thư mục dữ liệu:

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

Thư mục quốc gia cho ví dụ này là `$CC_BASE/citizenchain-cn/`. `--base-path` trỏ đến thư mục mẹ của thư mục quốc gia và ID quốc gia được xác định theo quy tắc chuỗi. Khi chạy ở chế độ nền trong một thời gian dài, các tham số khởi động, môi trường và người dùng đang chạy đã được xác minh sẽ được ghi vào dịch vụ hệ thống và người quản lý dịch vụ sẽ giám sát việc thoát và khởi động lại.

| giao diện | Ví dụ mặc định | Mục đích |
|---|---|---|
| P2P | `30333`, truyền WSS | Phát hiện nút, truyền bá mạng lưới các khối và giao dịch |
| RPC gốc | `https://127.0.0.1:9944` | Truy vấn khách hàng và gửi giao dịch, sử dụng kết nối TLS của nút |
| RPC HTTPS bên ngoài | Được quốc gia triển khai và đăng ký | Cung cấp khả năng truy vấn, đọc bằng chứng và gửi giao dịch cần thiết cho các chuỗi tương thích |
| OnState | Được hiển thị bởi trang nền tảng | Cổng thông tin doanh nghiệp tổ chức trong trình duyệt |

P2P và RPC đều có công dụng của chúng. Phần phụ trợ chuỗi chéo định vị RPC ngang hàng theo CC58, được xác minh bằng xác minh thời gian chạy ở cả hai đầu; phạm vi phương pháp, chứng chỉ và chính sách truy cập của RPC công cộng được định cấu hình theo tài liệu triển khai.

Kiểm tra sau khi khởi động**Băm gốc thực tế, PeerId, trạng thái đồng bộ hóa và chiều cao xác nhận cuối cùng**. Tham gia PoW có thể điều chỉnh luồng khai thác, tài khoản thưởng và cấu hình GPU được hỗ trợ nếu cần; Nút tổ chức chịu trách nhiệm bỏ phiếu cuối cùng GRANDPA cũng phải nhập khóa được ủy quyền của nó và hoàn thành cấu hình quyền và dịch vụ trên chuỗi. Các nút thông thường được kết nối với mạng không tự động đạt được tiêu chuẩn bỏ phiếu của tổ chức.

<a id="national"></a>

## Tạo quốc gia của riêng bạn CitizenChain

Các nhóm kỹ thuật ở mỗi quốc gia độc lập phân nhánh, phát triển, xây dựng và phát hành các gói cài đặt. Chia sẻ các giao thức tương tác tương thích trong khi vẫn duy trì việc tạo, tài khoản, sổ cái và hệ thống độc lập của quốc gia.

1. **xác định hệ thống quốc gia.** Thiết lập các khu vực hành chính, loại tổ chức, vị trí, chức vụ, thẩm quyền, ngưỡng biểu quyết, phát hành, tiêu hủy và tỷ lệ, đồng thời chuẩn bị nội dung sách trắng, hiến pháp và nền tảng tổ chức của quốc gia.
2. **Chọn danh tính quốc gia và điều chỉnh mã.** Chọn thông tin đăng ký CC58 theo mã quốc gia; hoàn thành việc điều chỉnh quốc gia các quy tắc kinh doanh, thư mục tổ chức, nền tảng và thử nghiệm trong Fork của riêng bạn.
3. **tạo và đóng băng quá trình tạo.** chuẩn bị tài khoản ban đầu, quyền hạn, khóa công khai và số dư của quốc gia, tạo ra các quy tắc chuỗi của quốc gia, kiểm tra hàm băm tạo và gốc trạng thái, đồng thời phân phối cùng một `chains/citizenchain-xx.json` cho tất cả các nút.
4. Nền tảng tổ chức và nút triển khai **.** sử dụng các thư mục dữ liệu độc lập, nhận dạng mạng, cổng và chứng chỉ để hoàn tất quá trình đồng bộ hóa, tính xác thực, chữ ký và sự chấp nhận của cơ quan tổ chức.
5. Khả năng tương tác chấp nhận và đăng ký **.** Đăng ký hoàn toàn chuỗi nội địa và RPC trong CC58, xác nhận rằng thời gian chạy thực sự chạy trên mỗi chuỗi có thể tương tác bao gồm đăng ký và giao thức tương thích, đồng thời xác minh chuyển chuỗi chéo, hoàn tiền khi hết hạn và chuyển tiếp chuỗi phát hành cần thiết.
6. **được phát hành và duy trì độc lập.** lưu mã nguồn, gói nút, thời gian chạy, bản ghi chấp nhận và đặc tả chuỗi tương ứng, đồng thời xử lý các nâng cấp tiếp theo theo các quy tắc quản trị quốc gia.

Mã quốc gia có trách nhiệm lựa chọn trạng thái đăng ký; khu vực hành chính, thể chế, chính quyền và hệ thống tiền tệ vẫn do quốc gia quyết định thực hiện. Các bản cập nhật CC58 có hiệu lực khi cung cấp phần mềm và thời gian chạy tương ứng; quyền truy cập vào các chuỗi hiện có yêu cầu phải hoàn thành thỏa thuận và bằng chứng chấp nhận. Đăng ký chuỗi là quyền truy cập kỹ thuật, danh tính chính thức và quyền công dân của quốc gia được xác nhận theo hệ thống quốc gia.

Để biết đường dẫn sửa đổi hoàn chỉnh, tạo, lệnh triển khai và các bước chấp nhận, hãy xem danh sách triển khai [CitizenChain danh sách triển khai](../../../CitizenChainDeployment.md). `crosschain-relay` CLI dành riêng có thể được sử dụng để vận hành, bảo trì và chẩn đoán độc lập; đường dẫn xử lý tự động của quá trình chuyển giao máy tính để bàn hiện tại được hiển thị ở trên.

<a id="architecture"></a>

## Kiến trúc kỹ thuật và phân công lao động mã nguồn

### Bốn thành phần chính của kho mã này

| Thư mục | Chủ đề | Trách nhiệm và công nghệ chính |
|---|---|---|
| [`node/`](../../../node/) | Chương trình nút Nút | Rust, libp2p, RocksDB; Tạo khối PoW, nối dây cuối cùng GRANDPA, bảo vệ hiến pháp và bảo vệ nút; Máy tính để bàn Tauri / React |
| [`runtime/`](../../../runtime/) | Thời gian chạy Runtime | Dựa trên Polkadot SDK / FRAME, sử dụng WASM để triển khai các quy tắc nhận dạng, tài khoản, tài sản, phát hành, tổ chức, biểu quyết, luật pháp và quản trị |
| [`onstate/`](../../../onstate/) | OnState TrênTrung Quốc | Rust/Axum, PostgreSQL, Phản ứng; bàn làm việc tổ chức theo mô-đun, đăng nhập, quản lý doanh nghiệp và quản lý dữ liệu cục bộ |
| [`onapp/`](../../../onapp/) | Ứng dụng trên chuỗi OnApp | Máy chủ dùng chung, ứng dụng cá nhân, không gian làm việc cho tổ chức tư nhân và các mô-đun kinh doanh Tuyu |

PoW chịu trách nhiệm tạo khối và GRANDPA chịu trách nhiệm xác nhận cuối cùng. Giao dịch tài khoản gốc áp dụng quy tắc chữ ký theo giai đoạn trên chuỗi: sr25519 và ML-DSA-65 được hỗ trợ trong giai đoạn khởi tạo và ML-DSA-65 được sử dụng trong thời gian chạy; ví và nút phải phù hợp với quy tắc giai đoạn của chuỗi mục tiêu.

Dự án cũng được kết nối với các giao dịch và RPC tương thích với Ethereum. Các ví, công cụ hợp đồng và phương thức gọi có liên quan phải kiểm tra các khả năng được hỗ trợ bởi thời gian chạy hiện tại.

### Tiếp tục khẳng định vị trí và đạt được

```text
citizenchain/
├── node/
│   ├── exchange/               # Chuyển tài sản xuyên chuỗi, hoán đổi và truy vấn kết quả thực thi
│   │   ├── transfer/           # Tin nhắn được nhắm mục tiêu, bằng chứng giao hàng, thanh toán và hoàn tiền
│   │   └── exchange/           # Trao đổi ví và báo giá tương tự của chuỗi hiện tại
│   ├── frontend/               # Giao diện máy tính để bàn nút
│   ├── guard/                  # Hiến pháp và chuỗi vệ binh nhà nước
│   └── src/                    # Lưu trữ nút, RPC, khởi động và vòng đời
├── runtime/
│   ├── genesis/             # Loại chia sẻ, dữ liệu quốc gia, danh tính, phí và các quy tắc khác
│   ├── trade/crosschain/ # Giao thức truyền tải và thích ứng mỏng AMM ngược dòng
│   ├── vote/           # Công cụ bỏ phiếu được chia sẻ
│   ├── entity/                 # Các tổ chức công cộng và tư nhân
│   ├── governance/             # Nâng cấp, hủy và xác minh quản lý khóa
│   └── issuance/               # Các mô-đun phân phối khác nhau
├── onstate/                    # Máy chủ nền tảng và mô-đun kinh doanh của tổ chức
├── onapp/                      # Máy chủ ứng dụng, ứng dụng cá nhân, tổ chức tư nhân và các mô-đun Tuyu
├── assets/                     # readme/ hình minh họa và icons/ biểu tượng sản phẩm
├── chains/                     # Văn bản quy định dây chuyền của mỗi nước
├── crates/                     # Các thành phần được chia sẻ trong kho này
└── scripts/                    # Xây dựng, phân phối thời gian chạy và tập hợp tài nguyên nền tảng tổ chức
```

### sản phẩm hỗ trợ

| Sản phẩm | Định vị |
|---|---|
| [CitizenApp · Công dân](https://github.com/crcfrcn/citizenapp) | Các nút ánh sáng được nối mạng iOS / Android, ví nóng, tương tác nhận dạng và bỏ phiếu |
| [Ví công dân · CitizenWallet](https://github.com/crcfrcn/citizenwallet) | Quản lý, xem xét và ký tài khoản ngoại tuyến iOS / Android |
| [CitizenSDK · Gói phần mềm công dân](https://github.com/crcfrcn/citizensdk) | Tài khoản, địa chỉ, chữ ký, ứng dụng khách nhẹ và khả năng quét mã QR được chia sẻ |
| [CitizenServe · CitizenServe](https://github.com/crcfrcn/citizenserve) | Dịch vụ ngoài chuỗi độc lập cho thiết bị đầu cuối di động |
| [CC58](../../../cc58/) | Tên chuỗi quốc gia, tiền tố địa chỉ, tiền tệ, độ chính xác, danh tính sáng tạo, RPC và thông tin đăng ký khác |

### Xây dựng từ nguồn

Đầu tiên chọn mã nguồn để gửi và giữ lại file khóa. Phiên bản công cụ và ma trận nền tảng dựa trên [`scripts/config.mjs`](../../../scripts/config.mjs). Để biết các phần phụ thuộc gốc và các bước xây dựng chính thức, hãy xem [GitHub Actions](../../../.github/workflows/). Tuyên bố hiện tại sử dụng Rust `1.97.1`, Node.js `25.2.1`, Protobuf `35.0` và PostgreSQL `19.0`; các bản dựng dành cho máy tính để bàn cũng yêu cầu trình biên dịch của nền tảng tương ứng, các phần phụ thuộc gốc Tauri và các công cụ đóng gói.

Mục xây dựng là:

```sh
node scripts/build.mjs macos
node scripts/build.mjs windows
node scripts/build.mjs linux-arm
node scripts/build.mjs linux-amd
```

**Chọn một lệnh tại một thời điểm phù hợp với kiến trúc CPU và máy chủ xây dựng của bạn.** Đây là các mục xây dựng sau khi định cấu hình các phần phụ thuộc. Các bản dựng chuyên dụng không phải gốc cần chuẩn bị thư mục phân phối PostgreSQL `CITIZENCHAIN_PG_DIST`, đường dẫn Protoc và các môi trường khác theo quy trình làm việc tương ứng; Chữ ký chính thức, công chứng và phát hành macOS trên mỗi nền tảng sử dụng cấu hình quy trình làm việc. Sản phẩm được đặt tại `target/build/<平台>/artifact/`.

Gói cài đặt hoàn chỉnh bao gồm các tập lệnh để tập hợp các nút, giao diện người dùng, mô-đun OnState và tài nguyên đang chạy. Đối với các lệnh cụ thể để phát triển và thử nghiệm, bạn có thể tiếp tục xem Mô tả [Mô tả nút](../../../CitizenChainNode.md), [Mô tả thời gian chạy](../../../CitizenChainRuntime.md) và quy trình làm việc tương ứng.

<a id="docs"></a>

## Điều hướng tài liệu

| Tài liệu | Đọc nội dung |
|---|---|
| Giấy trắng [CitizenChain báo cáo chuyên sâu](../../../CitizenChainWhitepaper.md) | Khái niệm dự án, thiết kế chuỗi có chủ quyền, phát hành tiền tệ, nhận dạng, quản trị và các sản phẩm hỗ trợ |
| [CitizenChain danh sách triển khai](../../../CitizenChainDeployment.md) | Sự thích ứng, tạo, nút, RPC của National Fork, khả năng tương tác và chấp nhận |
| Mô tả nút [Mô tả nút](../../../CitizenChainNode.md) | Nút, ví, khai thác, tổ chức và chức năng máy tính để bàn |
| [Mô tả thời gian chạy](../../../CitizenChainRuntime.md) | Danh tính, tài sản, tổ chức, biểu quyết và quy tắc công khai trên chuỗi |
| [OnState giải thích](../../../CitizenChainOnState.md) | Tổ chức bàn làm việc, đăng nhập, vị trí và xử lý kinh doanh |

## Tham gia phát triển và cấp phép

Các vấn đề có thể được báo cáo qua [Issues](https://github.com/crcfrcn/citizenchain/issues) và các cải tiến được gửi qua Yêu cầu kéo. Các thay đổi liên quan đến tài khoản, quyền, biểu quyết, tạo, tiền tệ hoặc giao thức chuỗi chéo phải được đồng bộ hóa với các tài liệu và sự chấp nhận tương ứng, đồng thời phải làm rõ phạm vi tương thích của chúng.

Mã độc lập của **trong kho này áp dụng MIT**. Các thành phần thượng nguồn, sửa đổi phái sinh và phân phối kết hợp vẫn giữ nguyên các điều khoản áp dụng tương ứng, xem [LICENSE](../../../LICENSE), [Apache-2.0](../../../LICENSE-APACHE-2.0) và [GPL-3.0](../../../LICENSE-GPL-3.0). Cảm ơn Polkadot SDK và các dự án nguồn mở ngược dòng khác nhau.

---

Bản dịch này là bản dịch máy; các lệnh, đường dẫn và tên giao diện vẫn giữ nguyên và ý nghĩa kỹ thuật tuân theo văn bản gốc tiếng Trung giản thể. [简体中文](../../../README.md)
