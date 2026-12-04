# ADR 0008: Modüller notch'a içeriği sunum olaylarıyla verir

- **Tarih:** 2026-11-28
- **Durum:** Kabul edildi
- **İlgili:** NF-11, N-04, N-09, N-11, M-03, M-04, 8.1 #11, 8.1 #12; spike 07

## Bağlam
`Module` arayüzünde çizim kancası yok, modüller de birbirini çağırmıyor (NF-11). Modüller notch'ta içerik göstermeli: medya şarkıyı, Pomodoro kalan süreyi, sistem olayları kısa genişlemeyi. Hangi içeriğin gösterileceğine sabit bir öncelik sırası karar verir (N-09, 8.1 #11).

## Seçenekler
1. **Sunum olayları (seçilen).** Modül görünümünü olay yoluna koyar; `ng-notch` toplar, seçer, çizer.
2. Modül çizim kancası (`fn draw(&self, painter)`). Modülü `ng-render`'a bağlar, her kare için modülü çağırır ve hata yalıtımını çizim yoluna taşır. Reddedildi.

## Karar
**Olaylar** (`ng_core::Event`):
- `Present { module, class, view }`: sunum ekler ya da günceller. Aynı modülden gelen yeni sunum eskisinin yerine geçer.
- `Withdraw { module }`: sunumu geri çeker.
- `Pulse { module, view }`: kısa genişleme isteği (N-04 "olay gelince otomatik açılma"). Notch kısa süre genişler, sonra önceki duruma döner. Birden fazla istek sırayla gösterilir (Figma 09: öğe başına 1,5 s).
- `view` kutulanır (`Box<ViewState>`), böylece küçük olaylar kanalda büyük bir enum taşımaz.

**Görünüm** (`ng_core::present::ViewState`):
- İkon kimliği, ana ve ikincil metin, ilerleme, vurgu rengi, görsel, `live` bayrağı.
- **İlerleme bir başlangıç noktasıdır, oran değildir:** `Progress { position, at, duration, rate }`.
  - Notch bundan tek bir compositor doğrusal animasyonu kurar (M-04).
  - Modül yalnızca çal, duraklat veya sarma olduğunda yeniden gönderir. Saniyede bir uyandırma yoktur (NF-01; spike 07: ilerleme yerelde hesaplanır).
- **Görsel çözülmüş piksellerdir:** `ImageHandle { width, height, pixels: Arc<[u8]> }` (PBGRA).
  - Modül görseli kendi arka plan iş parçacığında çözer (`ng_render::image::decode`, ~16 ms). UI iş parçacığı yalnızca GPU'ya yükler.
  - Eşitlik `Arc::ptr_eq` ile ölçülür: aynı kapak yeniden gönderilirse yeniden yüklenmez.
- Bu türler kişisel veri taşıyabilir. Log API'si yalnızca `&'static str` aldığı için log'a yazılamazlar.

**Öncelik (N-09, 8.1 #11 ve #12):**
- Modüllerin bildirdiği sınıflar: `CriticalTime`, `AgentApproval`, `Pomodoro`, `Media`, `Info`.
- "Kullanıcının o an etkileşimde olduğu öğe" bir sınıf değildir. Onu yalnızca notch bilir (son tıklanan veya üzerine gelinen sunum). Seçici bunu sınıf sırasının üstüne bir kural olarak uygular.
- Ayarlardaki sıra `PriorityItem` listesidir: `Interaction` + beş sınıf. Kullanıcı sırayı değiştirebilir. Bilinmeyen öğeler atılır, eksikler varsayılan sırayla sona eklenir.
- Kapalı notch'ta tek ana öğe ve en fazla bir ikincil nokta gösterilir. Gerisi açık notch'tadır.

**`ng-notch` bir `Module` değildir:**
- Pencereleri ve GPU'yu sahiplenir. `ModuleHost`'un dışında kalır.
- Uygulama döngüsü boşaltılan her olayı önce modüllere (`ModuleHost::dispatch`), sonra notch'a iletir.
- Hata yalıtımı:
  - Notch çağrıları `catch_unwind` ile sarılır. Panik olursa notch devre dışı kalır, log'a sabit bir tür yazılır, uygulama ve modüller çalışmaya devam eder (NF-06).
  - Pencere yordamları zaten `ng_platform::guard::guarded` içindedir.

**Komutlar ters yönde de olaydır:** notch'tan modüle giden komutlar (ör. medya için oynat/duraklat, sarma, oturum seçimi) adım 4'te `Event` varyantı olarak eklenir. Notch modülü çağırmaz.

## M-03 notu: ses dalgası süstür
- SRS M-03 yalnızca "animasyonlu ses dalgası" ister.
- Dalga gerçek ses seviyesini göstermez. `live` iken DComp'ta tekrarlayan bir compositor animasyonu olarak oynar, duraklatılınca durur. CPU kare üretmez.
- Gerçek seviye WASAPI loopback gerektirir. Bu, ses çalarken sürekli CPU harcar ve NF-01/NF-04 ile çelişir, bu yüzden kullanılmaz (kullanıcı kararı, 2026-11-28).

## Sonuçlar
- Modüller `ng-render`'a bağımlı olmaz. Yalnızca görsel çözmek için `ng_render::image::decode`'u kullanabilirler; bu güvenli bir fonksiyondur, `unsafe` sınırı değişmez.
- Medya modülü (adım 4) bu türlerle yazılır. İlerleme ve dalga uyandırma üretmez.
- Zamanlayıcı kimlik aralıkları tek yerde tutulur:
  - `TimerRegistry` 1'den yukarı sayar.
  - Uygulama ve notch zamanlayıcıları `0x4000_xxxx` aralığındadır.
  - Kayıt zamanlayıcıları modüllere `Event::TimerFired` olarak ulaşır (adım 3, dilim 5).

## Ek (2026-11-29, adım 4): panel ayrıntısı ve komutlar
**Panel ayrıntısı:**
- `ViewState.detail: Option<Box<Detail>>` modüle özgü panel verisini taşır.
- Genel alanlar (`primary`, kapak, ilerleme, `live`) aynı kalır.
- İlk varyant `Detail::Media(MediaDetail)` (Figma 04):
  - oynatıcı adı, sanatçı, `PlayStatus`
  - yetenekler (önceki, sonraki, oynat/duraklat, sarma)
  - oturum listesi (`SessionItem`, M-05)

**Oturum anahtarı:**
- `SessionItem.key`'i modül verir.
- Uygulama kimliğinden (AUMID) türetilmez: Edge/Chrome'da her sekme ayrı bir oturumdur ve sekmeler aynı AUMID'yi paylaşır.

**Komutlar:**
- `Event::Command { module, command }` ile gider:
  - `Command::Media(MediaCommand)`: `TogglePlay`, `Next`, `Previous`, `Seek(Duration)`, `Select(key)`
- Notch komutu olay yoluna koyar; yalnızca kimliği eşleşen modül uygular.

**Ayar:** `[media] glow` (X-01, varsayılan açık).

## Ek 2 (2026-11-29, adım 5): sözler
**Sonuç olayı:**
- Sözler `Present` ile gelmez. Öncelik seçicide ayrı bir öğe olmazlar; medya görünümüne eklenirler.
- Söz modülü sonucu `Event::Lyrics { track: TrackKey, state: Box<LyricsState> }` ile verir.
- `LyricsState` şunlardan biridir:
  - `Loading`
  - `Synced` (zaman damgalı satırlar)
  - `Plain` (düz satırlar)
  - `Instrumental`
  - `NotFound`
  - `Failed { retry_in }`

**Şarkı anahtarı:**
- `TrackKey` medya görünümünden üretilir: etkin oturum, başlık, sanatçı ve albümün FNV-1a özeti.
- Söz modülü ve notch aynı anahtarı hesaplar. Notch, çalan şarkıyla eşleşmeyen geç sonucu düşürür.
- Süre anahtara girmez, çünkü SMTC süreyi başlıktan sonra bildirebiliyor.

**Modülün girdisi:**
- Söz modülü notch'u ya da medya modülünü çağırmaz.
- Çalan şarkıyı, olay yolunda bütün modüllere dağıtılan medya `Present`/`Withdraw` olaylarından okur.
- `MediaDetail.album` bu yüzden eklendi.

**Komutlar:** `Command::Lyrics(LyricsCommand)`.
- `Want(bool)`: sözler ekranda mı. İstek yalnızca o zaman gider (ADR 0013).
- `Retry`: kullanıcı "Tekrar dene"ye bastı.

**Ayar:** `[lyrics] open_in = "notch" | "window" | "last"` (M-08, varsayılan `notch`).

## Ek 3 (2026-11-29, görsel tur 2): seçici ikonları
- `SessionItem.icon: Option<ImageHandle>`: oynatıcı seçicisinin satır ve çip ikonu.
- **Uygulamalar:** ikon Shell'den gelir (`ng_platform::app_icon`):
  - önce `shell:AppsFolder\<AUMID>`;
  - AUMID bir exe adıysa çalışan sürecin exe dosyası.
- **Tarayıcı oturumları:** site ikonu için siteye istek gerekirdi; bu NF-08'in ağ izin listesine aykırı ve SMTC site adresini vermiyor. Satırda oturumun kendi kapağı gösterilir; yoksa tarayıcının ikonu.
- İkonlar medya iş parçacığında önbelleğe alınır:
  - uygulama ikonu AUMID başına bir kez;
  - tarayıcı kapağı şarkı adı değişince yenilenir.
- Notch ikonları görünüm başına bir kez GPU'ya yükler; eşitlik tampon kimliğiyledir. İkon yoksa Figma'daki harf kutusu çizilir.

## Ek 4 (2026-12-04): ses düzeyi
- `MediaCommand::{ReadVolume, SetVolume(yüzde), SetMuted}`: notch → medya modülü.
- `Event::Volume { module, volume: Option<Volume> }`: medya modülü → notch. `Present`'in parçası değildir; sürüklerken her adımda bütün görünüm yeniden kurulmasın.
- Ses, gösterilen SMTC oturumunun uygulamasınındır: `ng_platform::audio` uygulama kimliğini (AUMID) Windows ses oturumunun süreciyle eşler (mağaza uygulamasında paket ailesi, diğerlerinde exe adı). Sistem ses düzeyine dokunulmaz.
- Yalnızca çubuk açılınca, oynatıcı değişince ve ayardan sonra okunur; dinleme ve polling yok. Çubuk açıkken ses karıştırıcısından yapılan değişiklik görünmez.
