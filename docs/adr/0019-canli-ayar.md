# ADR 0019: Ayar dosyası tek yoldan yazılır ve çalışırken yeniden okunur

- **Tarih:** 2026-12-05
- **Durum:** Kabul edildi
- **İlgili:** V-04, S-01, S-03, S-06, NF-04, NF-09, ADR 0015, ADR 0017

## Bağlam
V-04 tema ve şeklin yeniden başlatmadan değişmesini ister. Faz 2'de ayar penceresi gelecek; o zamana kadar ayarların çoğu yalnızca `config.toml`'dan değişir ve uygulama dosyayı yalnızca açılışta okuyordu.

## Karar
**Tek yazma yolu (`ng_core::config::ConfigFile`):**
- Yazmadan hemen önce dosya yeniden okunur, istenen alanlar değiştirilir, atomik yazılır. Daha yeni sürümün dosyasına dokunulmaz.
- Yazılan ayar geri döner; uygulama onu da uygular.

**İzleme (`ng_platform::watch::DirWatch`):**
- Ayar klasörü belgelenmiş `FindFirstChangeNotificationW` ile izlenir (alt klasörler hariç). İş parçacığı değişikliğe kadar uyur; polling yok.
- Art arda bildirimler 200 ms sessizlikten sonra tek bildirim olur ve `Event::ConfigChanged` gider.
- Dosyanın son görülen metni tutulur. Metin aynıysa (uygulamanın kendi yazımı, `state.toml` ya da klasördeki başka bir dosya) hiçbir şey yapılmaz.

**Çalışırken bozuk dosya:**
- Çözümlenemeyen ya da boş dosya taşınmaz ve eski ayar sürer (`config / reload_invalid`). Açılıştaki `.bak` kuralından (NF-09) bilerek farklıdır: düzenleyici yarım kayıt bırakmış olabilir.

**Uygulama:**
- Notch'u ilgilendiren bir alan değiştiyse bütün pencereler yeniden kurulur (`Notch::apply_config`); kısayol yeniden kaydedilir. Açık panel ve menü kapanır, süzülen pencere yeniden açılır.
- Dil değişince metinler yeniden yüklenir.
- `[update] check` güncelleme modülüne `UpdateCommand::SetAuto` komutuyla gider.

## Sonuçlar
- Yerinde kaydeden bir düzenleyicinin yarım yazdığı ama çözümlenebilen metin kısa süre uygulanabilir; sonraki bildirim düzeltir.
- Menüden görünüm seçmek dosyayı baştan üretir; elle eklenen yorumlar kaybolur. Elle düzenleme artık desteklenen bir yol olduğu için bu önemlidir; ayar penceresiyle yeniden ele alınabilir.
- Dosyada henüz uygulanmamış bir dış değişiklik varken menüden seçim yapılırsa ikinci bir yeniden kurulum olur ve menü kapanır.
