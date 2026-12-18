# 🛡 DedupPrint

[English](#english) | [العربية](#العربية)

---

## English

**DedupPrint** is a lightweight, security-hardened local print deduplication gateway written in **Native Rust** for **Windows, Linux, and macOS**.  
It prevents accidental duplicate printouts across gyms, clinics, offices, and multi-branch centers — compatible with any network printer (**RAW 9100 / LPR 515 / IPP 631 / OS Spooler**), including **InBody / Lookin'Body120** report printers.

### Key Features
- **Cross-Platform (Windows / Linux / macOS):** Native Windows Spooler + silent UAC self-elevation (zero console flash), plus native CUPS (`lpadmin`) support on Linux and macOS.
- **Anti-Bypass Direct Printer Shield:** Hide direct OS printer queues in one click (keeping drivers safely installed) so staff can only print through DedupPrint, with one-click restore anytime.
- **Driver Vault:** Pick directly from installed OS drivers (auto-filtered from Windows virtual printers) or upload official vendor drivers (`.inf`, `.zip`, `.ppd`) into the built-in Driver Vault.
- **Multi-Virtual-Printer Routing + Per-Gate Cooldown:** Run up to 20 independent local virtual printers (`127.0.0.1:9100`, `9101`, ...), each with its own cooldown, B&W/Color type, per-document **Unlock**, and one-click **Apply to All** control.
- **Analytics, Savings & Native Excel (`.xlsx`) Reports:** Dedicated tab tracking printed sheets, duplicates blocked, separate **B&W vs. Color** sheet costs, custom Unicode currency, Overall/Per-Printer SVG charts, daily calendar export modal, and styled multi-sheet **Excel (`.xlsx`)** exports (zero external dependencies) with an interactive **Search & Filter** sheet for Event Logs.
- **Fast, Multi-Threaded Local UI & Tamper-Evident Security:** Multi-threaded loopback-only Web UI (`127.0.0.1`) with background OS cache warm-up, `settings.json` & `locks.json` sealed with **Windows DPAPI + HMAC-SHA256**, `PBKDF2-SHA256` (200k), strict `Host`, `X-CSRF-Token`, and `CSP`.
- **Full Arabic (RTL) & English (LTR) Localization:** Instant switching across all 4 tabs, SNMP statuses, event logs, and exported Excel workbooks.

### Interface Preview

| Control Panel | Drivers & Anti-Bypass |
| :---: | :---: |
| ![Control Panel](docs/screenshots/01_control_panel.jpg) | ![Drivers & Anti-Bypass](docs/screenshots/02_drivers_anti_bypass.jpg) |

| Analytics & Savings | Event Logs |
| :---: | :---: |
| ![Analytics & Savings](docs/screenshots/03_analytics_savings.jpg) | ![Event Logs](docs/screenshots/04_event_logs.jpg) |

### License
Licensed under the **Apache License, Version 2.0** — see [LICENSE](LICENSE).

---

## العربية

**DedupPrint** هي بوابة طباعة محلية خفيفة ومؤمّنة مكتوبة بلغة **Rust** لأنظمة **Windows وLinux وmacOS**، مصممة لمنع تكرار الطباعة بالخطأ وتوفير الورق والحبر في الجيمات، العيادات، والمكاتب.  
تعمل مع أي طابعة شبكة (**RAW 9100 / LPR 515 / IPP 631 / طابعات النظام**)، بما في ذلك طابعات تقارير **InBody / Lookin'Body120**.

### أهم المميزات
- **دعم متعدد المنصات (Windows / Linux / macOS):** دعم كامل لويندوز بدون أي ومضة موجه أوامر، ودعم CUPS (`lpadmin`) على Linux وmacOS.
- **درع منع الالتفاف (Anti-Bypass):** إخفاء طابور الطابعة المباشرة بضغطة واحدة (مع بقاء التعريف محفوظًا في النظام) لمنع الموظفين من تجاوز البوابة، مع إمكانية الاستعادة الفورية.
- **مخزن التعريفات (Driver Vault):** الاختيار المباشر من تعريفات النظام المثبّتة (بعد استبعاد الطابعات الوهمية) أو رفع التعريفات الرسمية يدويًا (`.inf` / `.zip` / `.ppd`) وحفظها داخل التطبيق.
- **طابعات وهمية متعددة + مهلة مستقلة وفك حظر فردي:** حتى 20 طابعة وهمية مستقلة مع مهلة منع تكرار لكل طابعة، تصنيف **أبيض وأسود / ألوان**، زر **فك الحظر** لكل مستند محظور، وزر **تطبيق على الكل**.
- **التحليلات والتوفير وتقارير Excel الحقيقية (`.xlsx`):** متابعة المطبوع والمحظور، تكلفة منفصلة للورقة **الأبيض والأسود** مقابل **الألوان**، عملة عربية أو إنجليزية مخصصة، رسم بياني عام أو لكل طابعة، تصدير بتقويم يومي إلى ملفات **Excel (`.xlsx`)** منسّقة متعددة الأوراق مع ورقة **بحث وتصنيف** تفاعلية لسجل الأحداث.
- **واجهة سريعة متعددة الخيوط وأمان محكم ضد التلاعب:** خادم محلي متعدد الخيوط `127.0.0.1` فقط مع تخزين مؤقت ذكي، وحماية **DPAPI + HMAC-SHA256**، و`PBKDF2-SHA256` (200 ألف دورة)، وحماية `CSRF` و`Host` و`CSP`.
- **دعم كامل للعربية (RTL) والإنجليزية (LTR):** تبديل فوري في جميع التبويبات الـ 4 وسجل الأحداث وحالات SNMP وملفات Excel المصدَّرة.

### الترخيص
مرخّص بموجب رخصة **Apache 2.0** — راجع ملف [LICENSE](LICENSE).
