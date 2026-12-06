# ADR 0029: Takvim kütüphanesi (ICS, RRULE, saat dilimleri)

- **Tarih:** 2026-12-06
- **Durum:** Kabul edildi
- **İlgili:** C-01..C-05, NF-04, NF-06; ADR 0016

## Bağlam

Takvim modülü (Faz 3) ICS yayınlarından (Google, Outlook, üniversite ders programı) ders ve
toplantıları gösterir. Ders programları haftalık yinelenir, yaz saati geçişinden sonra da aynı
duvar saatinde kalmalıdır; taşınan ya da iptal edilen dersler `RECURRENCE-ID` ve `EXDATE` ile gelir.
Windows'ta sistem saat dilimi veritabanı yoktur.

## Karar

- **Kütüphane önce:** `crates/ng-mod-calendar` saf kütüphane; ağ, dosya, arayüz ve günlük yok.
  Ağ ve önbellek sonraki dilimde, arayüz ondan sonra.
- **Tarih/saat:** `jiff` 0.2, gömülü saat dilimi veritabanıyla (`tzdb-bundle-always`). Başka
  bağımlılık eklenmedi; `cargo deny` temiz.
- **Yineleme etkinliğin kendi diliminde açılır:** `TZID` varsa o dilimde, `Z` ise UTC'de, dilimsiz
  ve tüm gün etkinlikleri kullanıcının diliminde. Böylece yaz saati geçişinde duvar saati sabit kalır;
  olmayan saat (geçiş boşluğu) bir saat ileri alınır.
- **Windows dilim adları** (`Turkey Standard Time`) IANA'ya bir tabloyla çevrilir; bilinmeyen dilim
  etkinliği sessizce atlar, takvimin geri kalanı çalışır (NF-06).
- **RRULE alt kümesi:** `DAILY/WEEKLY/MONTHLY/YEARLY`, `INTERVAL`, `COUNT`, `UNTIL`, `BYDAY` (aylıkta
  sıra numaralı), `BYMONTHDAY` (negatif dahil), `BYMONTH`, `WKST`. Desteklenmeyen kural (`BYSETPOS`,
  `HOURLY` vb.) yalnızca ilk gerçekleşmeyi gösterir; yanlış tekrar üretmekten iyidir.
- **`COUNT` `EXDATE`'ten önce sayılır** (RFC 5545). `RECURRENCE-ID` ile taşınan ders asıl
  gerçekleşmenin yerine geçer, kendi yeni saatiyle gösterilir.
- **Sınırlar:** yalnızca istenen pencere açılır (sınırsız kural donmaz); en çok 20 000 etkinlik ve
  5 000 gerçekleşme; üretim üst sınırı vardır. Bozuk girdi hata vermez, atlanır.
- **Gizlilik:** ICS adresleri ve etkinlik başlıkları günlüğe yazılmaz.

## Kaynak ve yenileme (dilim 2)

- **Adres:** yalnızca `https://`; `webcal://` ve `webcals://` HTTPS'e çevrilir, düz `http://` ve
  kimlik bilgili (`kullanıcı:parola@`) adresler reddedilir. Mevcut WinHTTP istemcisi kullanılır
  (ADR 0013): TLS 1.2+, HTTPS'ten HTTP'ye yönlendirme yok, yanıt üst sınırı 8 MiB.
- **Ağ izni (NF-08):** takvim adresleri yalnızca kullanıcının girdiği ICS adresleridir; başka
  sunucuya istek gitmez. Hiç adres yoksa ağ açılmaz.
- **Önbellek:** `%LOCALAPPDATA%\NotchGlow\cache\calendar\<adres özeti>.ics`; adres diske yazılmaz,
  yazma atomik, en çok 20 dosya. Açılışta önbellekten ağ beklemeden yayın yapılır (çevrimdışı çalışır).
- **Yenileme:** tek iş parçacığı, başarıdan 30 dk, hatadan 5 dk sonra; "şimdi yenile" iletisi.
  Tek zamanlayıcı, polling yok (NF-04). Başarısız turda eski veri korunur; takvim olmayan yanıt
  (giriş sayfası) hata sayılır ve önbelleği ezmez.

## Sonuçlar

- Kütüphane tek başına test edilir (RRULE, DST, geçersiz girdi). Faz 3 çıkış ölçütü olan
  "RRULE ve yaz saati testleri" burada karşılanır.
- İkili boyutu gömülü saat dilimi verisi kadar büyür; ölçüm sürüm öncesi yapılır.
