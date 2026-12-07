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

## Notch'ta gösterim (dilim 3)

- **Modül:** `CalendarModule` takvimleri `plan()` ile notch'a sunar. Öncelik sınıfı: etkinliğe 5 dk
  kala `CriticalTime`, daha önce `Info`. Hap yalnızca 60 dk kala görünür; öncesinde ve sürerken
  sunum "boşta" sayılır (yalnızca Takvim sekmesinde görünür). Tüm gün etkinlikleri şimdilik sıradaki
  sayılmaz.
- **Zaman:** modül tek duvar saati alarmı kurar (60 dk, 5 dk, başlangıç, bitiş, gece yarısı).
  Geri sayımın dakika/saniye değişimini notch kendi tek atımlık zamanlayıcısıyla çizer.
- **Rozet:** ilk `CATEGORIES` değeri; `DERS` açık gri, diğerleri yeşil (Figma'da iki örnek var).
- **Kaynak:** `config.toml` `[[calendar.sources]]` (`name`, `url`; en çok 5), Ayarlar › Takvim'den
  yönetilir (aşağıya bakın). Geliştirme derlemesi düz `http://` adrese izin verir.
- **Türetilenler (Figma'da yok):** süren etkinlik (yeşil kalan süre), boş ve çevrimdışı durumlar,
  "Güncellenemedi" etiketi.

## Ayarlar sayfası ve kendiliğinden açma (dilim 4)

- **Ekleme:** adres alanına yazılır ya da yapıştırılır (kutu açılınca pano, `CF_UNICODETEXT`, en çok
  4096 birim, okunur; geçerliyse alana gelir). Yalnızca `https://`, `webcal://`, `webcals://` kabul
  edilir. Yapıştırılan adreste ve listede yalnızca ana makine görünür (`host/…`); geçersiz pano
  içeriği gösterilmez; adres günlüğe yazılmaz. Elle yazılan metin açık görünür. İmleç gezdirme yok
  (sondan yazma ve silme). Ad, ana makineden türetilir. Şemasız ve
  `http://` adres `https://` yapılır; uygun olmayan yapıştırmada uyarı yazılır.
- **Canlı uygulama:** `[calendar]` değişince uygulama modüle `CalendarSetup` yollar; yalnızca adresler
  ya da aralık değiştiyse yayın yeniden kurulur. Modül her kaynağın durumunu (`ok`, son güncelleme)
  `CalendarStatus` ile ayarlara bildirir; rozet "Güncellendi 14:32" (yeşil) ya da "Güncellenemedi" (kırmızı).
- **C-05:** `auto_open` açıkken modül etkinliğe 10 ve 1 dk kala `Pulse` yollar (kapalı notch'taki hap
  kısa genişlemede çizilir). Alarm anları 60/10/5/1 dk; alarm en çok 5 sn geç gelse açar, yenileme
  gibi başka tetikler açmaz; aynı (etkinlik, dakika) ikilisi iki kez açmaz.
- **Gizlilik (NF-08):** ağ yalnızca kullanıcının eklediği ICS adreslerine gider; sürüm notlarına yazılır.

## Sonuçlar

- Kütüphane tek başına test edilir (RRULE, DST, geçersiz girdi). Faz 3 çıkış ölçütü olan
  "RRULE ve yaz saati testleri" burada karşılanır.
- İkili boyutu gömülü saat dilimi verisi kadar büyür; ölçüm sürüm öncesi yapılır.
