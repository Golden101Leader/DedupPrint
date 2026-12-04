# 🛡 DedupPrint (v1 Beta)

[English](#english) | [العربية](#العربية)

---

## English

**DedupPrint** is a lightweight, security-hardened local Windows print deduplication gateway written in **Native Rust (x64)**.  
It prevents accidental duplicate printouts across gyms, clinics, offices, and multi-branch centers — compatible with any Windows network printer (**RAW 9100 / LPR 515 / IPP 631 / Windows Spooler**), including **InBody / Lookin'Body120** report printers.

### Key Features
- **Multi-Virtual-Printer Routing:** Create up to 20 independent local virtual printers (`127.0.0.1:9100`, `9101`, ...) routing to separate target printers.
- **Smart Deduplication:** Content fingerprinting with configurable cooldown windows to block accidental repeat prints and track sheets saved.
- **Tamper-Evident Security:** `settings.json` and `locks.json` are sealed with Windows **DPAPI + HMAC-SHA256**. Unauthorized manual edits automatically trigger a factory reset instead of bypassing password protection.
- **Hardened Local Web UI:** Loopback-only (`127.0.0.1`), PBKDF2-SHA256 (200,000 iterations) admin password, strict `Host` validation, `X-CSRF-Token`, `HttpOnly; SameSite=Strict` cookies, and `CSP` headers.
- **Full Arabic & English Support:** Instant AR/EN switching across the UI, live SNMP printer statuses, and event logs.
- **Optional Windows Auto-Start:** One-click Windows Task Scheduler setup (`DedupPrint_AutoStart`) for all users at logon.

### Quick Start
1. Download `DedupPrint.exe` from the **Releases** page (or build from source using `build.bat` / `cargo build --release`).
2. Run `DedupPrint.exe` and create your admin password (minimum 8 characters).
3. Select a **Driver Source** printer and click **Install / Update Virtual Printer**.
4. Enter your target **Printer IP**, click **Save All Settings**, and point your apps to print to **DedupPrint**.

### Data & Factory Reset
Settings are stored in `%LOCALAPPDATA%\DedupPrint`. If you forget the admin password, delete that folder and restart the app to perform a clean factory reset.

### License
Licensed under the **Apache License, Version 2.0** — see [LICENSE](LICENSE).

---

## العربية

**DedupPrint** هي بوابة طباعة محلية خفيفة ومؤمّنة لنظام ويندوز مكتوبة بلغة **Rust (x64)**، مصممة لمنع تكرار الطباعة بالخطأ وتوفير الورق والحبر في الجيمات، العيادات، والمكاتب.  
تعمل مع أي طابعة شبكة على ويندوز (**RAW 9100 / LPR 515 / IPP 631 / طابعات ويندوز**)، بما في ذلك طابعات تقارير **InBody / Lookin'Body120**.

### أهم المميزات
- **دعم عدة طابعات وهمية:** إنشاء حتى 20 طابعة وهمية مستقلة (`127.0.0.1:9100`، `9101`...) وتوجيه كل واحدة إلى طابعة حقيقية مختلفة.
- **منع التكرار الذكي:** فحص بصمة محتوى الورقة مع فترة حظر قابلة للتخصيص لمنع الطباعة المكررة وحساب عدد الأوراق التي تم توفيرها.
- **حماية ضد التلاعب:** ملفات الإعدادات والأقفال (`settings.json` و`locks.json`) محمية بـ **Windows DPAPI + HMAC-SHA256**؛ وأي تعديل يدوي غير مصرح به يمسح الإعدادات ويعيد ضبط المصنع بدل تجاوز كلمة المرور.
- **واجهة تحكم محلية مؤمّنة:** تعمل محليًا فقط على `127.0.0.1` بكلمة مرور مشفّرة (`PBKDF2-SHA256` بـ 200,000 دورة)، وحماية `CSRF` و`Host` و`CSP`.
- **دعم كامل للعربية والإنجليزية:** تبديل فوري للغة في الواجهة، حالة الطابعة (SNMP)، وسجل الأحداث بالكامل.
- **تشغيل تلقائي اختياري:** تثبيت بضغطة واحدة في جدولة مهام ويندوز (`DedupPrint_AutoStart`) للعمل لجميع المستخدمين عند تسجيل الدخول.

### البدء السريع
1. حمّل `DedupPrint.exe` من صفحة **Releases** (أو ابنِ المشروع من الكود عبر `build.bat` أو `cargo build --release`).
2. شغّل `DedupPrint.exe` وأنشئ كلمة مرور للمدير (8 أحرف على الأقل).
3. اختر **الطابعة المصدر للتعريف** واضغط **تثبيت/تهيئة الطابعة الوهمية**.
4. اكتب **IP الطابعة** المستهدفة، اضغط **حفظ جميع الإعدادات**، واجعل برامجك تطبع على طابعة **DedupPrint**.

### مسار البيانات وإعادة ضبط المصنع
تُحفظ الإعدادات داخل مجلد `%LOCALAPPDATA%\DedupPrint`. في حال نسيان كلمة المرور، احذف هذا المجلد وأعد تشغيل البرنامج للبدء من جديد.

### الترخيص
مرخّص بموجب رخصة **Apache 2.0** — راجع ملف [LICENSE](LICENSE).
