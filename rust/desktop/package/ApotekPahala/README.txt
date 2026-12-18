APOTEK PAHALA - Pharmacy Intelligence (Aplikasi Desktop Native Windows)
========================================================================

CARA INSTALASI (disarankan)
1. Jalankan ApotekPahala-Setup.exe, ikuti wizard sampai selesai.
   Aplikasi terpasang di %LOCALAPPDATA%\ApotekPahalaRust dengan ikon
   di Start Menu (dan Desktop bila dicentang).
2. Buka aplikasi dari ikon tersebut. LOGIN: admin/admin123 atau
   petugas/petugas123 (ganti password lewat aplikasi bila perlu).

CARA PORTABLE (tanpa setup)
1. Ekstrak ZIP, jalankan Install.bat untuk membuat shortcut.
2. Atau langsung klik dua kali apotek-desktop.exe.

CATATAN
- Aplikasi ini adalah program desktop native (.exe), BUKAN aplikasi web.
  Jendela aplikasi langsung terbuka; browser tidak diperlukan.
- Server lokal (apotek-server.exe) dijalankan otomatis oleh aplikasi
  desktop di port 8000 (bisa diganti lewat env var PORT/APOTEK_PORT).
- Data tersimpan di folder aplikasi\storage (database SQLite).
  Folder tersebut juga berisi secret.key yang dibuat otomatis saat
  pertama kali jalan. JANGAN hapus folder storage bila ingin data tetap ada.
- Bila database dihapus, aplikasi akan men-seed ulang data dari
  folder datasets\real dan melatih model (butuh beberapa menit sekali ini).
- Syarat sistem: Windows 10/11 64-bit. Tidak perlu Python/Rust/browser.
- Untuk menghapus: jalankan Uninstall dari Add/Remove Programs
  (khusus instalasi Setup), atau hapus shortcut dengan Uninstall.bat
  lalu hapus folder aplikasi (khusus portable).
