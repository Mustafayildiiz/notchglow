# ADR 0013: Şarkı sözleri LRCLIB'den, yalnızca sözler ekrandayken istenir

- **Tarih:** 2026-11-29
- **Durum:** Kabul edildi
- **İlgili:** M-06, M-07, M-08, NF-04, NF-06, NF-08; SRS 8.1 #13; ADR 0008

## Bağlam
M-06 şarkı sözlerinin açık ya da ücretsiz bir servisten çekilip şarkıyla senkron gösterilmesini istiyor. Servisin kullanım koşulları eklemeden önce kontrol edilmeli. Servis çökerse medya modülü etkilenmemeli.

SRS 8.1 #13 servisi LRCLIB olarak belirliyor:
- API anahtarı yok; her istekte User-Agent gönderilir.
- 429 yanıtında `Retry-After`'a uyulur.
- Şarkı başına tek istek yapılır, sonuç yerelde önbelleğe alınır.
- Ekranda "Sözler: LRCLIB" yazar.

**Koşul kontrolü (2026-11-29).** Okunan sayfalar: `https://lrclib.net/docs.md`, `llms.txt`, ana sayfa ve `db-dumps`.
- Kullanım koşulu ya da lisans sayfası yok.
- Belgelerde yalnızca şu ifadeler geçiyor: "openly accessible to all users and applications. No API key is required" ve "LRCLIB is a free service, so it relies on clients behaving considerately".
- Sözler üçüncü tarafların telifli metnidir.

Kullanıcı bu bulguyla devam etmeyi onayladı. NotchGlow sözleri yalnızca gösterir ve kullanıcının diskinde önbelleğe alır. Sözler dağıtılmaz, depoya ve log'a girmez; testlerde özgün örnek metin kullanılır.

**Belgedeki API (2026-11-29):**
- **İstek:** `GET https://lrclib.net/api/get`. Parametreler:
  - `track_name`, `artist_name`: zorunlu
  - `album_name`: isteğe bağlı, önerilen
  - `duration`: isteğe bağlı, 1–3600 s
- **Eşleşme:** süre ±2 s içindeyse.
- **Yanıt:** `syncedLyrics` (LRC), `plainLyrics` (ikisi de null olabilir) ve `instrumental`.
- **Hatalar:**
  - 404 `TrackNotFound`. Eksik şarkılar sonradan eklenebilir.
  - 429 `RateLimitExceeded` ve 503 `ServerOverloaded`, `Retry-After` ile.
  - Bozuk parametrede düz metin gövde.
- **Kurallar:** "Your client **must** honor `Retry-After`", isteğe %30'a kadar rastgele ek bekleme önerilir. İstekler sıralı gönderilir.

## Seçenekler
**Ağ katmanı:**
1. **WinHTTP, `ng-platform`'da güvenli sarmalayıcıyla (seçilen).**
   - Hafif ve belgelidir; vekil sunucuyu kendisi bulur (`WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY`).
   - `unsafe` yalnızca ng-platform'da kalır.
2. `Windows.Web.Http.HttpClient`.
   - Güvenli WinRT API'sidir.
   - Ama WinINet önbelleğine yazar ve daha fazla DLL yükler.
3. Bir HTTP crate'i (ureq, reqwest). Ek bağımlılık ve TLS yığını getirir; "ek crate yok" kuralına aykırıdır.

**JSON:**
1. **`Windows.Data.Json`, WinRT (seçilen).** Belgelidir, ek crate gerektirmez ve güvenli API'dir.
2. `serde_json`. Yol haritası bu crate'i yalnızca araç ve testlerde kullanmaya izin veriyor.

## Karar
**İstek anı.** Sözler yalnızca ekrandayken istenir: notch'un söz görünümü ya da süzülen pencere açıkken. Kullanıcı sözleri hiç açmazsa dinlediği şarkılar LRCLIB'e gitmez (kullanıcı kararı).

**Modül.** Sözler ayrı bir modüldür: `ng-mod-lyrics`, `#![forbid(unsafe_code)]`, kendi iş parçacığı.
- Çalan şarkıyı medya modülünün `Present` olayından okur.
- Sonucu `Event::Lyrics` ile verir (ADR 0008 eki 2).
- Ağ hatası, panik ya da takılma medya modülünü etkilemez.

**Şarkı başına tek istek.** Yalnızca `/api/get` kullanılır.
- Arama yok; albümsüz ikinci deneme yok.
- Bulunamadı ve enstrümantal sonuçları oturum boyunca yeniden istenmez.

**Önbellek.**
- Yer: `%LOCALAPPDATA%\NotchGlow\cache\lyrics\`. Roaming profile gitmez.
- Üst sınır 2 MB / 500 dosya; en eskisi silinir.
- "Bulunamadı" kayıtları 24 saat geçerlidir.

**Yeniden deneme.**
- **Ağ hatası ya da zaman aşımı (~10 s):** 30 s sonra kendiliğinden denenir, en fazla 3 kez. Bu süre Figma 08 "Söz servisi yanıt vermedi" ekranından gelir. Sonra yalnızca "Tekrar dene" düğmesi kalır.
- **429 ve 503:** `Retry-After` artı %0–30 ek bekleme. `Retry-After` 30 s'den uzunsa o kazanır.
- **Beklemenin koşulu:** yalnızca sözler ekrandayken. Polling yoktur (NF-04).

**User-Agent:** `NotchGlow/<sürüm> (https://github.com/Mustafayildiiz/notchglow)`.

**Kaynak gösterimi.** "Sözler: LRCLIB" yazısı söz satırlarının altında, küçük ve soluk durur. Süzülen pencerede ilerleme çubuğunun üstündedir. Figma'da bu yazı yok; yerini kullanıcı seçti.

**Log.** Yalnızca sabit türler yazılır (`lyrics_http_failed`, `lyrics_rate_limited`, `lyrics_cache_io`). Başlık, sanatçı ve söz metni yazılmaz.

## Sonuçlar
- Sözler ilk açıldığında kısa bir yüklenme görünür; önbellekteki şarkılar anında gelir.
- Tarayıcı videolarında başlık çoğu zaman "Sanatçı - Şarkı (Official Video)" biçimindedir ve LRCLIB bulamaz. Başlık temizleme ayrı bir karardır.
- Ağ ve JSON yolu sahte bir yerel sunucuyla CI'da test edilir. Ürün adresi `https://lrclib.net` sabittir; testlerde taban adres enjekte edilir.
- SRS önerileri:
  - 8.1 #13'e kaynak yazısının yeri ve istek anı eklensin.
  - M-06'ya koşul kontrolünün sonucu not edilsin.

## Ek 1 (2026-12-04): diğer oynatıcılar için temizleme ve tek arama
Kullanıcı denemesi: sözler yalnızca Spotify'da bulunuyordu. Aynı şarkıyla yapılan denemede nedenler görüldü:
- **Apple Music** sanatçı alanına "Sanatçı — Albüm" yazıyor, albümü boş bırakıyor → 404.
- **Tarayıcılar** video başlığını ve kanal adını veriyor ("Sanatçı - Şarkı (Official Video)", "SanatçıVEVO") → 404.
- Klibin süresi albüm kaydından farklı olabiliyor.

**Karar:**
1. Medya modülü Apple Music'in alanını sanatçı ve albüm olarak ayırır; notch'taki sanatçı satırı da düzelir.
2. Söz modülü istekten önce başlığı ve sanatçıyı temizler (`query.rs`, saf ve testli). Albüm veren oynatıcıların başlığı bölünmez.
3. `/api/get` 404 dönerse **bir kez** `/api/search` yapılır. Yalnızca başlığı ve sanatçısı tutan kayıtlar kabul edilir; süresi en yakın (en çok 5 s fark) senkron kayıt, yoksa düz metin kullanılır.

"Şarkı başına tek istek" kuralı böylece "en fazla iki istek" oldu; istek yine yalnızca sözler ekrandayken gider ve sonuç önbelleğe alınır. Eski "bulunamadı" kayıtları yok sayılır.
