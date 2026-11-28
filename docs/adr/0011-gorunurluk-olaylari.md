# ADR 0011: Görünürlük, monitör ve tam ekran kararları olay güdümlü

- **Tarih:** 2026-11-28
- **Durum:** Kabul edildi
- **İlgili:** N-04, N-05, N-07, N-10, NF-01, NF-04; spike 03

## Bağlam
Varsayılan görünürlük Akıllı (N-10): masaüstünde görünür, tam ekranda veya bir pencere notch alanını örtünce gizlenir, fare üst kenara gelince açılır. Varsayılan monitör modu Aktif monitör (N-05, kullanıcı kararı 2026-11-28). Tam ekranda notch her modda gizlenir (N-07). Kısayol Win + Alt + N (N-04, Figma 07).

Bunların hepsi için şu soruların cevabı gerekir:
- Ön plandaki pencere hangisi?
- Nerede duruyor?
- Tam ekran mı?

Polling yasak (NF-04).

## Karar

**Olay kaynakları** (`ng_platform::shell`):

| Kaynak | Ne için | Ne zaman kurulu |
| --- | --- | --- |
| `EVENT_SYSTEM_FOREGROUND` | Aktif monitör, örtülme, topmost'u yeniden uygulama, tam ekran yedek sorgusu | her zaman |
| `EVENT_SYSTEM_MOVESIZEEND` | Taşıma veya boyutlama bitti | her zaman |
| `EVENT_SYSTEM_MINIMIZESTART` / `END` | Küçültme | her zaman |
| `EVENT_OBJECT_LOCATIONCHANGE` | Başlık çubuğuna çift tıklayıp büyütme, Win+↑ gibi taşıma dışı konum değişimleri | yalnızca Akıllı modda |
| `ABN_FULLSCREENAPP` (döngü penceresi `ABM_NEW` ile AppBar) | Tam ekran açıldı veya kapandı | her zaman |
| `SHQueryUserNotificationState` | Tam ekran ipucu (D3D tam ekran, sunum, BUSY) | ön plan değişiminde |
| `RegisterHotKey` | Kısayol | kısayol tetikleyicisi açıkken |

Kancalar `WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS` ile kurulur. Geri çağrı bu iş parçacığında, mesaj beklenirken gelir.

**Geri çağrı iş yapmaz.**
- Olayı süzer, bekleyen bit kümesine ekler ve döngüye tek bir mesaj bırakır.
- Döngü bunu `Signal::Shell` olarak iletir.
- İşleyici meşgulse bitler geri konur ve yeniden denenir.
- Bu, pencere yordamlarındaki yeniden giriş kuralıyla aynıdır.

**Konum olayları baştan süzülür ve birleştirilir** (kullanıcı geri bildirimi 2026-11-28):
- Kancada yalnızca `OBJID_WINDOW` + `CHILDID_SELF` olayları geçer. İmleç ve düzeltme işareti olayları hemen döner.
- Bunlardan da yalnızca ön plan penceresininki geçer. Ucuz denetimler önce yapılır, `GetForegroundWindow` sonra çağrılır.
- Geçen olay değerlendirilmez. Yalnızca bit kurulur ve 100 ms'lik tek atımlık bir zamanlayıcı başlatılır; zamanlayıcı zaten kuruluysa dokunulmaz.
- Zamanlayıcı dolunca tek bir sinyal gider. Sürüklemedeki yüzlerce olay saniyede ~10 sinyale iner. Pencere durunca hiçbir şey çalışmaz.
- Yalnızca taşıma, küçültme ve ön plan olaylarıyla yetinmek bir boşluk bırakırdı: başlık çubuğuna çift tıklayıp büyütmek yalnızca konum olayı üretir.

**Tam ekran kuralı (N-07):**
- `QUNS_RUNNING_D3D_FULL_SCREEN` ve `QUNS_PRESENTATION_MODE` kesindir: notch her monitörde gizlenir.
- `QUNS_BUSY` ("tam ekran uygulama veya sunum ayarları") ve `ABN_FULLSCREENAPP` hangi monitörde olduğunu söylemez. Bu yüzden yalnızca ön plan penceresi o görünümün monitörünü tamamen kaplıyorsa sayılır.
- 2026-11-28 denemesi: geliştirme makinesinde ana monitörü tamamen kaplayan, maximized olmayan bir ön plan penceresi vardı (gerçek tam ekran). `QUNS_BUSY` doğruydu; ana monitördeki notch gizlendi, ikinci monitördeki gizlenmedi. (İlk yorum "BUSY tam ekran yokken de dönüyor" idi; pencere incelenince düzeltildi.)
- Ekranı kaplayan (maximized, `IsZoomed`) pencere tam ekran sayılmaz; o durum örtülmedir. Görev çubuğu olmayan ikinci monitörde ve otomatik gizlenen görev çubuğunda böyle bir pencere monitörün tamamına eşit olur. 2026-11-28 denemesinde bu, `IsZoomed` denetimi yokken notch'u ikinci monitörde gereksiz gizledi (göz atma şeridi de kalktı).
- Karar monitör başınadır: ikinci monitördeki tam ekran yalnızca oradaki notch'u gizler.

**Örtülme:**
- Ön plan penceresinin DWM çerçevesi (`DWMWA_EXTENDED_FRAME_BOUNDS`; görünmez kenarlıklar hariç) notch'un kapalı şekliyle kesişiyorsa notch örtülmüş sayılır.
- Yok sayılan pencereler: masaüstü (`Progman`, `WorkerW`), görev çubukları, bu süreç, küçültülmüş, görünmez veya gizlenmiş (cloaked).
- Yalnızca ön plan penceresi dikkate alınır. Arkadaki pencerelerin örtmesi notch'u gizlemez.

**Göz atma şeridi (N-10):**
- Göz atma ve Akıllı modda notch gizliyken üst kenarda 1 DIP yüksekliğinde, notch genişliğinde bir pencere kalır. Fare olayı bu şeritten gelir; polling yapılmaz.
- Tam ekranda şerit de yoktur (N-07).

**Testler:**
- CI'da saf mantık çalışır: süzme kararı, bit kümesi ayrımı, kısayol ayrıştırıcısı.
- Gerçek masaüstü oturumu isteyen kanca, AppBar ve kısayol testleri `#[ignore]` olur ve yerelde `cargo test -p ng-platform -- --ignored` ile çalışır. GitHub'ın Windows çalıştırıcısında etkileşimli masaüstü yok.

## Ölçüm (2026-11-28, notchglow.exe, 77e5310)
| Senaryo | CPU % | Bellek |
| --- | --- | --- |
| Ürün varsayılanı (Akıllı + Aktif, 4 kanca), örtülü, boşta 60 s | 0,000 | 1,08 MB |
| Akıllı, ön plan penceresi 10 s sürükleniyor (382 hareket, notch örtülüp açılıyor) | 0,059 | 0,25 MB |

Kullanıcı bilgisayarı kullanırken alınan ölçümler %0,018–0,026 çıktı; yöntem dışıdır, kapı ölçümü dokunulmadan tekrarlanır.

## Sonuçlar ve riskler
- **Her monitörde kipi:** tam ekran kararı yalnızca ön plan penceresine bakar. Odak 1. monitördeyken 2. monitörde oynayan tam ekran video, oradaki notch'u gizlemez. Varsayılan Aktif monitör kipini etkilemez; bilinen sınırlama.
- **Aktif monitör yeniden kurulumu:** odak monitör değiştirince görünümler yeniden kurulur. 116 yeniden kurulum denemesinde tanıtıcı, GDI/USER nesnesi ve iş parçacığı sayısı sabit kaldı, commit +0,4 MB (`--debug-rebuilds`).
- **Şerit tıklama yutar:** ekranı kaplayan bir tarayıcının sekme çubuğunun en üst 1 px'lik satırı, notch genişliğinde şerit tarafından yakalanır. Şerit yalnızca notch gizliyken ve notch genişliğinde vardır.
- **`ABN_FULLSCREENAPP` her durumda gelmeyebilir:** yedek olarak ön plan değişiminde `SHQueryUserNotificationState` sorgulanır.
- **Kısayol başka bir uygulamada kayıtlıysa:** `hotkey_in_use` log'lanır, uygulama çalışmaya devam eder. Kısayolu değiştirme ayarı Faz 2'de (S-08).
- **Ölçüm durma noktası:** varsayılan Akıllı mod üç kancayı her kurulumda açık tutar. Boşta CPU %0'dan saparsa kullanıcıya varsayılanı "Göz atma"ya çekmesi önerilir.
- **Gizliyken gelen kısa genişleme istekleri düşer.** Akıllı modda ekranı kaplayan bir pencere varken olay bildirimleri görünmez. Bu, adım 3 sonunda kullanıcıya açık soru olarak sunulur.
