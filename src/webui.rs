use crate::gate::GateServer;
use crate::settings::{self, AppSettings, PrinterRoute};
use crate::snmp::SnmpMonitor;
use rand::RngCore;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Method, Request, Response, Server};

const UI_HTML: &str = r#"<!DOCTYPE html>
<html lang="ar" dir="rtl">
<head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>DedupPrint</title>
<style>
:root{--bg:#f1f5f9;--card:#fff;--ink:#0f172a;--muted:#475569;--pri:#1d4ed8;--pri-h:#1e40af;--ok:#15803d;--warn:#b45309;--err:#b91c1c;--bd:#dbe3ee}
*{box-sizing:border-box;font-family:'Segoe UI',Tahoma,sans-serif}
body{margin:0;background:var(--bg);color:var(--ink);font-size:14px}
.wrap{max-width:1000px;margin:0 auto;padding:14px}
.topbar{display:flex;align-items:center;gap:10px;margin-bottom:10px;flex-wrap:wrap}
.brand{font-size:17px;font-weight:800;color:var(--pri)}
.card{background:var(--card);border:1px solid var(--bd);border-radius:12px;padding:15px;margin-bottom:12px;box-shadow:0 1px 3px rgba(15,23,42,.05)}
.rcard{background:#f8fafc;border:1px solid #cbd5e1;border-radius:10px;padding:12px;margin:10px 0}
.rhead{display:flex;flex-wrap:wrap;gap:8px;align-items:center;border-bottom:1px solid #e2e8f0;padding-bottom:8px;margin-bottom:8px}
.kpis{display:grid;grid-template-columns:repeat(3,1fr);gap:10px;margin-bottom:12px}
.kpi{background:var(--card);border:1px solid var(--bd);border-radius:10px;padding:11px 14px}
.kpi .kl{font-size:12px;color:var(--muted);font-weight:600}
.kpi .kv{font-size:22px;font-weight:800;margin-top:2px}
.wizard{background:#eff6ff;border:1px solid #bfdbfe;border-radius:10px;padding:12px 14px;margin-bottom:12px}
.wizard b{color:#1e3a8a}
.badge{padding:3px 9px;border-radius:999px;font-size:12px;font-weight:700}
.bg-ok{background:#dcfce7;color:var(--ok)} .bg-warn{background:#fef3c7;color:var(--warn)} .bg-err{background:#fee2e2;color:var(--err)}
.banner{padding:11px 14px;border-radius:10px;font-weight:700;margin-bottom:10px}
.b-ok{background:#dcfce7;color:var(--ok)} .b-warn{background:#fef3c7;color:var(--warn)} .b-err{background:#fee2e2;color:var(--err)}
.tabs{display:flex;gap:8px;margin-bottom:12px;flex-wrap:wrap}
.tab{padding:8px 16px;border:1px solid var(--bd);background:#fff;border-radius:8px;cursor:pointer;font-weight:600}
.tab.active{background:var(--pri);color:#fff;border-color:var(--pri)}
.row{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin:7px 0}
input,select{padding:7px 10px;border:1px solid #cbd5e1;border-radius:7px;font-size:13px;background:#fff}
input.ltr{direction:inherit;text-align:start;unicode-bidi:plaintext}
button{padding:7px 13px;border:1px solid #cbd5e1;background:#fff;border-radius:7px;cursor:pointer;font-weight:600;transition:background .15s}
button:hover{background:#f1f5f9}
button.pri{background:var(--pri);color:#fff;border-color:var(--pri)}
button.pri:hover{background:var(--pri-h)}
button.danger{background:var(--err);color:#fff;border-color:var(--err)}
button.danger:hover{background:#991b1b}
button.sm{padding:5px 10px;font-size:12px}
table{width:100%;border-collapse:collapse;font-size:12.5px}
th,td{border:1px solid var(--bd);padding:6px 8px;text-align:start;vertical-align:top}
th{background:#eef2f7}
tr.dup td{color:var(--warn);font-weight:600}
tr.err td{color:var(--err);font-weight:600}
tr:hover{background:#f8fafc;cursor:pointer}
.hidden{display:none!important}
.auth-box{max-width:410px;margin:60px auto;text-align:center}
.msg{margin-top:8px;font-weight:600}
.hint{color:var(--muted);font-size:12px;line-height:1.5}
.spacer{flex:1}
#toasts{position:fixed;bottom:16px;left:16px;right:16px;display:flex;flex-direction:column;align-items:center;gap:8px;pointer-events:none;z-index:9999}
.toast{pointer-events:auto;max-width:520px;padding:10px 16px;border-radius:9px;color:#fff;font-weight:600;box-shadow:0 6px 20px rgba(0,0,0,.18);white-space:pre-line;font-size:13px}
.t-ok{background:#15803d} .t-err{background:#b91c1c} .t-info{background:#1e40af}
.modal-bg{position:fixed;inset:0;background:rgba(15,23,42,.5);display:flex;align-items:center;justify-content:center;z-index:9000;padding:14px}
.modal{background:#fff;border-radius:12px;max-width:460px;width:100%;padding:18px;box-shadow:0 12px 32px rgba(0,0,0,.22)}
.modal h3{margin:0 0 10px 0;font-size:16px}
.modal pre{background:#f8fafc;border:1px solid var(--bd);padding:10px;border-radius:8px;white-space:pre-wrap;font-size:12.5px;max-height:260px;overflow:auto;direction:inherit;text-align:start;unicode-bidi:plaintext}
.btn-unsaved{background:#dc2626!important;border-color:#b91c1c!important;color:#fff!important;box-shadow:0 0 0 3px rgba(220,38,38,.28);animation:pulseRed 1.6s infinite}
.btn-unsaved:hover{background:#b91c1c!important}
@keyframes pulseRed{0%,100%{box-shadow:0 0 0 3px rgba(220,38,38,.28)}50%{box-shadow:0 0 0 6px rgba(220,38,38,.12)}}
.unsaved-bar{background:#fef2f2;border:1.5px solid #ef4444;color:#991b1b;padding:9px 14px;border-radius:10px;font-weight:700;font-size:13px;display:flex;align-items:center;justify-content:space-between;gap:10px;margin-bottom:10px}
</style>
</head>
<body>
<div id="authView" class="wrap hidden">
  <div class="card auth-box">
    <div class="row" style="justify-content:flex-end;margin-top:0">
      <button class="sm" onclick="toggleLang()" id="langBtnAuth">EN</button>
    </div>
    <h2 id="authTitle" style="margin-top:4px">DedupPrint</h2>
    <div id="tamperWarn" class="banner b-err hidden" style="font-size:12.5px;text-align:start"></div>
    <p id="authSub" class="hint"></p>
    <div class="row"><input id="pwd1" type="password" style="width:100%" onkeydown="if(event.key==='Enter')submitAuth()"></div>
    <div id="pwd2Row" class="row hidden"><input id="pwd2" type="password" style="width:100%" onkeydown="if(event.key==='Enter')submitAuth()"></div>
    <div class="row"><button class="pri" onclick="submitAuth()" style="width:100%" id="authBtn">متابعة</button></div>
    <div id="authMsg" class="msg" style="color:var(--err)"></div>
    <p id="forgotHint" class="hint hidden" style="margin-top:12px"></p>
  </div>
</div>

<div id="mainView" class="wrap hidden">
  <div class="topbar">
    <span class="brand">🛡 DedupPrint</span>
    <span class="spacer"></span>
    <button class="sm" onclick="toggleLang()" id="langBtnMain">EN</button>
    <button class="danger sm" onclick="exitApp()" id="btnExit">إغلاق البرنامج نهائياً</button>
  </div>

  <div id="banner" class="banner b-ok">...</div>
  <div id="unsavedBar" class="unsaved-bar hidden">
    <span id="unsavedText">🔴 يوجد تعديلات غير محفوظة — اضغط حفظ لتطبيقها</span>
    <button class="btn-unsaved sm" onclick="saveSettings()" id="btnSaveQuick">💾 حفظ الآن</button>
  </div>
  <div id="wizardBox" class="wizard hidden"></div>

  <div class="kpis">
    <div class="kpi"><div class="kl" id="kLblPrinted">إجمالي المطبوعات</div><div class="kv" id="kValPrinted" style="color:var(--pri)">0</div></div>
    <div class="kpi"><div class="kl" id="kLblBlocked">التكرارات الممنوعة (ورق موفّر)</div><div class="kv" id="kValBlocked" style="color:var(--ok)">0</div></div>
    <div class="kpi"><div class="kl" id="kLblLocks">الأقفال النشطة حالياً</div><div class="kv" id="kValLocks" style="color:var(--warn)">0</div></div>
  </div>

  <div style="font-weight:700;margin-bottom:10px;font-size:13px" id="snmpLine">—</div>

  <div class="tabs">
    <button id="tSetBtn" class="tab active" onclick="showTab('set')">⚙ إعدادات التحكم</button>
    <button id="tLogBtn" class="tab" onclick="showTab('log')">📋 سجل الأحداث</button>
  </div>

  <div id="tabSet">
    <div class="card">
      <div class="row" style="justify-content:space-between">
        <b id="hRoutes">الطابعات الوهمية (البوابات) ووجهاتها</b>
        <div class="row" style="margin:0">
          <button class="sm" onclick="loadPrinters().then(renderRoutes)" id="btnRefPrn">🔄 تحديث قائمة الطابعات</button>
          <button class="pri sm" onclick="addRoute()" id="btnAddRoute">➕ إضافة طابعة وهمية</button>
        </div>
      </div>
      <div class="hint" id="hintRoutes"></div>
      <div id="routesWrap"></div>
    </div>

    <div class="card">
      <b id="hDedup">منع التكرار</b>
      <div class="row"><label><input type="checkbox" id="cDedup"> <span id="lDedup">تفعيل منع التكرار</span></label></div>
      <div class="row">
        <button class="sm" onclick="setCool(10)" id="bC10">10 د</button>
        <button class="sm" onclick="setCool(30)" id="bC30">30 د</button>
        <button class="sm" onclick="setCool(60)" id="bC60">60 د</button>
        <span id="lCool">مخصص (دقيقة):</span><input id="nCool" type="text" inputmode="numeric" class="ltr" style="width:80px">
      </div>
    </div>

    <div class="card">
      <b id="hReprint">الأقفال وإعادة الطباعة اليدوية</b>
      <div class="row">
        <button class="sm" onclick="clearLocks()" id="btnClearLocks">فك الحظر الاستثنائي (مسح الأقفال)</button>
        <select id="cbRecent" style="min-width:300px"></select>
        <button class="sm" onclick="reprintSelected()" id="btnReprint">إعادة طباعة المحددة (مرة واحدة)</button>
      </div>
    </div>

    <div class="card">
      <b id="hOpts">خيارات وإجراءات</b>
      <div class="row">
        <label><input type="checkbox" id="cSpool"> <span id="lSpool">تنظيف طابور ويندوز تلقائياً</span></label>
        <span id="lSpoolAge">الأقدم من (دقيقة):</span><input id="nSpool" type="text" inputmode="numeric" class="ltr" style="width:70px">
      </div>
      <div class="row">
        <label><input type="checkbox" id="cToast"> <span id="lToast">إشعارات ويندوز المنبثقة</span></label>
        <label><input type="checkbox" id="cAuto"> <span id="lAuto">التشغيل التلقائي العادي (المستخدم الحالي)</span></label>
      </div>
      <div class="row">
        <label><input type="checkbox" id="cDump"> <span id="lDump">حفظ نسخ تشخيصية (يتوقف بعد 5 ملفات أو 10 د ويُحذف بعد 24 ساعة)</span></label>
      </div>
      <div class="row" style="padding-top:8px;border-top:1px solid #e2e8f0">
        <b id="hTask">جدولة ويندوز (Task Scheduler):</b>
        <span class="badge bg-warn" id="taskBadge">—</span>
        <button class="sm" onclick="installTask()" id="btnTaskAdd">📅 تثبيت كمهمة مجدولة (لكل المستخدمين)</button>
        <button class="sm" onclick="removeTask()" id="btnTaskDel">🗑 إزالة المهمة</button>
      </div>
      <div class="hint" id="hintTask"></div>
      <div class="row" style="padding-top:8px;border-top:1px solid #e2e8f0;margin-top:8px">
        <button class="pri" onclick="saveSettings()" id="btnSave">💾 حفظ جميع الإعدادات</button>
        <button onclick="openPwdModal()" id="btnChPwd">🔑 تغيير كلمة المرور</button>
        <button onclick="exportConfig()" id="btnExpCfg">⬇ تصدير الإعدادات</button>
        <button onclick="document.getElementById('cfgFile').click()" id="btnImpCfg">⬆ استيراد إعدادات</button>
        <input id="cfgFile" type="file" accept=".json" class="hidden" onchange="importConfig(this)">
        <button class="danger sm" style="margin-inline-start:auto" onclick="factoryReset()" id="btnReset">إعادة ضبط المصنع</button>
      </div>
    </div>
  </div>

  <div id="tabLog" class="hidden">
    <div class="card">
      <div class="row">
        <span id="lSrc">المصدر:</span>
        <select id="fSrc" onchange="loadLogs()">
          <option value="" id="optAll">الكل</option>
          <option value="GATE">[GATE]</option>
          <option value="PRINTER-SNMP">[PRINTER-SNMP]</option>
          <option value="WIN-SPOOLER">[WIN-SPOOLER]</option>
        </select>
        <span id="lSearch">بحث:</span><input id="fQ" oninput="debLogs()" style="width:200px">
        <a id="dlCsv" href="/api/export?csv=1" target="_blank"><button type="button" class="sm">CSV</button></a>
        <a id="dlTxt" href="/api/export?csv=0" target="_blank"><button type="button" class="sm">TXT</button></a>
      </div>
      <div style="max-height:460px;overflow:auto;margin-top:8px">
        <table><thead><tr><th style="width:145px" id="thTime">الوقت</th><th style="width:120px" id="thSrc">المصدر</th><th id="thMsg">التفاصيل (اضغط للنسخ)</th></tr></thead><tbody id="logBody"></tbody></table>
      </div>
    </div>
  </div>
</div>

<div id="modalBg" class="modal-bg hidden">
  <div class="modal">
    <h3 id="mTitle"></h3>
    <div id="mBody"></div>
    <div class="row" style="justify-content:flex-end;margin-top:14px" id="mBtns"></div>
  </div>
</div>
<div id="toasts"></div>

<script>
const I18N = {
  ar: {
    dir:'rtl', langBtn:'EN', exit:'إغلاق البرنامج نهائياً',
    setupTitle:'إنشاء كلمة مرور لأول مرة', loginTitle:'DedupPrint — تسجيل الدخول',
    setupSub:'اختر كلمة مرور قوية (8 أحرف على الأقل)', loginSub:'أدخل كلمة المرور لفتح لوحة التحكم',
    p1:'كلمة المرور (8 أحرف على الأقل)', p2:'تأكيد كلمة المرور', cont:'متابعة',
    forgot:'نسيت كلمة المرور؟ لحماية الأمان لا يمكن استعادة الإعدادات بدونها — لإعادة الضبط للمصنع ومسح كل البيانات احذف مجلد %LOCALAPPDATA%\\DedupPrint ثم افتح البرنامج.',
    tamper:'⚠ تنبيه أمني: تم اكتشاف تعديل يدوي في ملف الإعدادات، لذلك تم مسح جميع الإعدادات وإعادة الضبط للمصنع.',
    tabSet:'⚙ إعدادات التحكم', tabLog:'📋 سجل الأحداث',
    kPrinted:'إجمالي المطبوعات', kBlocked:'التكرارات الممنوعة (ورق موفّر)', kLocks:'الأقفال النشطة حالياً',
    hRoutes:'الطابعات الوهمية (البوابات) ووجهاتها', refPrn:'🔄 تحديث قائمة الطابعات', addRoute:'➕ إضافة طابعة وهمية',
    hintRoutes:'يمكنك إنشاء عدة طابعات وهمية (9100، 9101...) وكل واحدة توجّه إلى IP طابعة مستقل.',
    hDedup:'منع التكرار', lDedup:'تفعيل منع التكرار (إلغاؤه يرسل كل أمر طباعة دون حجب)', c10:'10 د', c30:'30 د', c60:'60 د', lCool:'مخصص (دقيقة):',
    hReprint:'الأقفال وإعادة الطباعة اليدوية', clearLocks:'فك الحظر الاستثنائي (مسح الأقفال)', reprint:'إعادة طباعة المحددة (مرة واحدة)',
    hOpts:'خيارات وإجراءات', lSpool:'تنظيف طابور ويندوز تلقائياً', lSpoolAge:'الأقدم من (دقيقة):',
    lToast:'إشعارات ويندوز المنبثقة', lAuto:'التشغيل التلقائي العادي (المستخدم الحالي)',
    lDump:'حفظ نسخ تشخيصية (يتوقف بعد 5 ملفات أو 10 د ويُحذف بعد 24 ساعة)',
    hTask:'جدولة ويندوز (Task Scheduler):', taskOn:'مثبّتة ✔', taskOff:'غير مثبّتة',
    taskAdd:'📅 تثبيت كمهمة مجدولة (لكل المستخدمين)', taskDel:'🗑 إزالة المهمة',
    hintTask:'تعمل عند تسجيل دخول أي مستخدم بعد 15 ثانية، بدون حد 72 ساعة، ومع إعادة تشغيل تلقائي عند التوقف.',
    save:'💾 حفظ جميع الإعدادات', saveNow:'💾 حفظ الآن', unsaved:'🔴 يوجد تعديلات غير محفوظة — اضغط حفظ لتطبيقها', chPwd:'🔑 تغيير كلمة المرور', expCfg:'⬇ تصدير الإعدادات', impCfg:'⬆ استيراد إعدادات', reset:'إعادة ضبط المصنع',
    lSrc:'المصدر:', optAll:'الكل', lSearch:'بحث:', thTime:'الوقت', thSrc:'المصدر', thMsg:'التفاصيل (اضغط للنسخ)',
    wiz:'<b>🚀 دليل الإعداد السريع (أول تشغيل):</b> 1) تم تعيين كلمة المرور ✔ &nbsp;←&nbsp; 2) اختر الطابعة المصدر واضغط <b>تثبيت/تهيئة هذه الطابعة</b> &nbsp;←&nbsp; 3) أدخل <b>IP الطابعة</b> واضغط <b>حفظ جميع الإعدادات</b>.',
    rTitle:'طابعة وهمية', rEnabled:'مفعّلة', rDel:'حذف', rName:'اسم الطابعة الوهمية:', rPort:'المنفذ المحلي:',
    rSrc:'الطابعة المصدر للتعريف:', rSrcPh:'-- اختر طابعة مثبتة --', rInstall:'تثبيت/تهيئة هذه الطابعة',
    rProto:'طريقة الإرسال:', rFb:'تجربة تلقائية لطريقة أخرى', rIp:'IP الطابعة:', rRawP:'منفذ RAW:',
    rLprP:'منفذ LPR:', rLprQ:'اسم الطابور:', rIppP:'منفذ IPP:', rIppPath:'المسار:', rWinT:'الطابعة المستهدفة:',
    rTest:'فحص الوجهة', rTestAll:'فحص كل المنافذ',
    ok:'موافق', cancel:'إلغاء', confirm:'تأكيد', copied:'تم النسخ إلى الحافظة'
  },
  en: {
    dir:'ltr', langBtn:'عربي', exit:'Exit App',
    setupTitle:'Create Admin Password', loginTitle:'DedupPrint — Sign In',
    setupSub:'Choose a strong password (minimum 8 characters)', loginSub:'Enter admin password to open control panel',
    p1:'Password (min 8 chars)', p2:'Confirm password', cont:'Continue',
    forgot:'Forgot password? For security, settings cannot be recovered without it. To factory-reset and wipe all data, delete %LOCALAPPDATA%\\DedupPrint and restart.',
    tamper:'⚠ Security Alert: Manual tampering in settings.json was detected. All settings were wiped (Factory Reset).',
    tabSet:'⚙ Control Panel', tabLog:'📋 Event Logs',
    kPrinted:'Total Printed', kBlocked:'Duplicates Blocked (Saved)', kLocks:'Active Locks',
    hRoutes:'Virtual Printers (Gates) & Targets', refPrn:'🔄 Refresh Printers', addRoute:'➕ Add Virtual Printer',
    hintRoutes:'Create multiple virtual printers (ports 9100, 9101...), each routing to its own target printer IP.',
    hDedup:'Deduplication', lDedup:'Enable duplicate print blocking', c10:'10m', c30:'30m', c60:'60m', lCool:'Custom (min):',
    hReprint:'Locks & Manual Reprint', clearLocks:'Clear All Locks', reprint:'Reprint Selected (Once)',
    hOpts:'Options & Actions', lSpool:'Auto-clean Windows Spooler', lSpoolAge:'Older than (min):',
    lToast:'Windows Tray Notifications', lAuto:'Standard Auto-Start (Current User)',
    lDump:'Save diagnostic dumps (stops after 5 files / 10m, pruned after 24h)',
    hTask:'Windows Task Scheduler:', taskOn:'Installed ✔', taskOff:'Not Installed',
    taskAdd:'📅 Install Scheduled Task (All Users)', taskDel:'🗑 Remove Task',
    hintTask:'Runs at logon for any user (15s delay), no 72h time limit, battery-safe, auto-restart on failure.',
    save:'💾 Save All Settings', saveNow:'💾 Save Now', unsaved:'🔴 Unsaved changes — click Save to apply', chPwd:'🔑 Change Password', expCfg:'⬇ Export Config', impCfg:'⬆ Import Config', reset:'Factory Reset',
    lSrc:'Source:', optAll:'All', lSearch:'Search:', thTime:'Time', thSrc:'Source', thMsg:'Details (click to copy)',
    wiz:'<b>🚀 Quick Setup (First Run):</b> 1) Password set ✔ &nbsp;→&nbsp; 2) Pick a Driver Source printer and click <b>Install Virtual Printer</b> &nbsp;→&nbsp; 3) Enter <b>Printer IP</b> and click <b>Save All Settings</b>.',
    rTitle:'Virtual Printer', rEnabled:'Enabled', rDel:'Remove', rName:'Virtual Printer Name:', rPort:'Local Port:',
    rSrc:'Driver Source Printer:', rSrcPh:'-- Select installed printer --', rInstall:'Install / Update Virtual Printer',
    rProto:'Protocol:', rFb:'Auto-fallback to other protocols', rIp:'Printer IP:', rRawP:'RAW Port:',
    rLprP:'LPR Port:', rLprQ:'Queue:', rIppP:'IPP Port:', rIppPath:'Path:', rWinT:'Target Printer:',
    rTest:'Test Target', rTestAll:'Scan All Ports',
    ok:'OK', cancel:'Cancel', confirm:'Confirm', copied:'Copied to clipboard'
  }
};

let lang='ar', csrfToken='', isSetup=false, debT=null, installedPrinters=[], routes=[], runningPorts=[], routeSnmp={};

function T(k){ return (I18N[lang]||I18N.ar)[k] || k; }
function toast(msg, kind='info'){
  const d=document.createElement('div'); d.className='toast t-'+kind; d.textContent=msg;
  document.getElementById('toasts').appendChild(d);
  setTimeout(()=>{ d.remove(); }, 4200);
}
function closeModal(){ document.getElementById('modalBg').classList.add('hidden'); }
function openModal(title, bodyHtml, btns){
  document.getElementById('mTitle').textContent=title;
  document.getElementById('mBody').innerHTML=bodyHtml;
  const bWrap=document.getElementById('mBtns'); bWrap.innerHTML='';
  btns.forEach(b=>{
    const el=document.createElement('button'); el.className=b.cls||''; el.textContent=b.text;
    el.onclick=()=>{ b.onClick(); };
    bWrap.appendChild(el);
  });
  document.getElementById('modalBg').classList.remove('hidden');
}
function askConfirm(title, text, onYes, danger=false){
  openModal(title, `<p style="margin:0;line-height:1.6">${esc(text)}</p>`, [
    {text:T('cancel'), onClick:closeModal},
    {text:T('confirm'), cls:danger?'danger':'pri', onClick:()=>{ closeModal(); onYes(); }}
  ]);
}
function showResultModal(title, text){
  openModal(title, `<pre>${esc(text)}</pre>`, [{text:T('ok'), cls:'pri', onClick:closeModal}]);
}

function applyLang(){
  const d = I18N[lang] || I18N.ar;
  document.documentElement.dir = d.dir;
  document.documentElement.lang = lang;
  document.getElementById('langBtnAuth').textContent = d.langBtn;
  document.getElementById('langBtnMain').textContent = d.langBtn;
  document.getElementById('btnExit').textContent = d.exit;
  document.getElementById('pwd1').placeholder = d.p1;
  document.getElementById('pwd2').placeholder = d.p2;
  document.getElementById('authBtn').textContent = d.cont;
  document.getElementById('forgotHint').textContent = d.forgot;
  document.getElementById('tamperWarn').textContent = d.tamper;
  document.getElementById('tSetBtn').textContent = d.tabSet;
  document.getElementById('tLogBtn').textContent = d.tabLog;
  document.getElementById('kLblPrinted').textContent = d.kPrinted;
  document.getElementById('kLblBlocked').textContent = d.kBlocked;
  document.getElementById('kLblLocks').textContent = d.kLocks;
  document.getElementById('hRoutes').textContent = d.hRoutes;
  document.getElementById('btnRefPrn').textContent = d.refPrn;
  document.getElementById('btnAddRoute').textContent = d.addRoute;
  document.getElementById('hintRoutes').textContent = d.hintRoutes;
  document.getElementById('hDedup').textContent = d.hDedup;
  document.getElementById('lDedup').textContent = d.lDedup;
  document.getElementById('bC10').textContent = d.c10;
  document.getElementById('bC30').textContent = d.c30;
  document.getElementById('bC60').textContent = d.c60;
  document.getElementById('lCool').textContent = d.lCool;
  document.getElementById('hReprint').textContent = d.hReprint;
  document.getElementById('btnClearLocks').textContent = d.clearLocks;
  document.getElementById('btnReprint').textContent = d.reprint;
  document.getElementById('hOpts').textContent = d.hOpts;
  document.getElementById('lSpool').textContent = d.lSpool;
  document.getElementById('lSpoolAge').textContent = d.lSpoolAge;
  document.getElementById('lToast').textContent = d.lToast;
  document.getElementById('lAuto').textContent = d.lAuto;
  document.getElementById('lDump').textContent = d.lDump;
  document.getElementById('hTask').textContent = d.hTask;
  document.getElementById('btnTaskAdd').textContent = d.taskAdd;
  document.getElementById('btnTaskDel').textContent = d.taskDel;
  document.getElementById('hintTask').textContent = d.hintTask;
  document.getElementById('btnSave').textContent = d.save;
  document.getElementById('btnChPwd').textContent = d.chPwd;
  document.getElementById('btnExpCfg').textContent = d.expCfg;
  document.getElementById('btnImpCfg').textContent = d.impCfg;
  document.getElementById('btnReset').textContent = d.reset;
  document.getElementById('lSrc').textContent = d.lSrc;
  document.getElementById('optAll').textContent = d.optAll;
  document.getElementById('lSearch').textContent = d.lSearch;
  document.getElementById('thTime').textContent = d.thTime;
  document.getElementById('thSrc').textContent = d.thSrc;
  document.getElementById('thMsg').textContent = d.thMsg;
  document.getElementById('wizardBox').innerHTML = d.wiz;
  if(!document.getElementById('authView').classList.contains('hidden')){
    document.getElementById('authTitle').textContent = isSetup ? d.setupTitle : d.loginTitle;
    document.getElementById('authSub').textContent = isSetup ? d.setupSub : d.loginSub;
  }
  if(routes.length) renderRoutes();
}
async function toggleLang(){
  lang = (lang === 'ar') ? 'en' : 'ar';
  applyLang();
  if(csrfToken){ await api('/api/lang', {lang}); await refreshStatus(); await loadLogs(); }
}

async function api(url, body){
  const headers = {};
  if(body !== undefined) headers['Content-Type'] = 'application/json';
  if(csrfToken) headers['X-CSRF-Token'] = csrfToken;
  const opt = body !== undefined ? {method:'POST', headers, body:JSON.stringify(body)} : {headers};
  const r = await fetch(url, opt);
  return {ok:r.ok, status:r.status, data:await r.json().catch(()=>({}))};
}
async function boot(){
  const r = await api('/api/auth/status');
  if(r.data.lang) lang = r.data.lang;
  if(r.data.csrf_token) csrfToken = r.data.csrf_token;
  if(r.data.authenticated){ applyLang(); enterMain(); return; }
  isSetup = !r.data.has_password;
  document.getElementById('authView').classList.remove('hidden');
  document.getElementById('pwd2Row').classList.toggle('hidden', !isSetup);
  document.getElementById('forgotHint').classList.toggle('hidden', isSetup);
  document.getElementById('tamperWarn').classList.toggle('hidden', !r.data.tamper_detected);
  applyLang();
}
async function submitAuth(){
  const p1=document.getElementById('pwd1').value, p2=document.getElementById('pwd2').value;
  const r = await api(isSetup?'/api/auth/setup':'/api/auth/login', {password:p1, confirm:p2});
  if(r.ok){
    if(r.data.csrf_token) csrfToken = r.data.csrf_token;
    document.getElementById('authView').classList.add('hidden');
    enterMain();
  } else {
    document.getElementById('authMsg').textContent = r.data.error || 'Error';
  }
}
async function enterMain(){
  document.getElementById('mainView').classList.remove('hidden');
  await loadPrinters(); await loadState(); await loadLogs();
  setInterval(refreshStatus, 2500);
}
function showTab(t){
  document.getElementById('tabSet').classList.toggle('hidden', t!=='set');
  document.getElementById('tabLog').classList.toggle('hidden', t!=='log');
  document.getElementById('tSetBtn').classList.toggle('active', t==='set');
  document.getElementById('tLogBtn').classList.toggle('active', t==='log');
  if(t==='log') loadLogs();
}
function setCool(v){ document.getElementById('nCool').value=v; }
function esc(s){ return String(s??'').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/"/g,'&quot;'); }

async function loadPrinters(){
  const r=await api('/api/printers');
  installedPrinters = r.data.printers || [];
}
function buildOpts(selected, placeholder){
  let html = placeholder ? `<option value="">${esc(placeholder)}</option>` : '';
  const seen = new Set();
  installedPrinters.forEach(p=>{ seen.add(p); html += `<option value="${esc(p)}"${p===selected?' selected':''}>${esc(p)}</option>`; });
  if(selected && !seen.has(selected)){ html += `<option value="${esc(selected)}" selected>${esc(selected)}</option>`; }
  return html;
}

function renderRoutes(){
  const wrap = document.getElementById('routesWrap');
  wrap.innerHTML = '';
  routes.forEach((rt, idx)=>{
    const mode = rt.target_mode === 'Windows' ? 'Windows' : (rt.protocol || 'Raw');
    const net = mode !== 'Windows';
    const fb = net && !!rt.fallback_enabled;
    const isUp = runningPorts.includes(+rt.listen_port);
    const sn = routeSnmp[rt.id] || {status:'—', warn:false};
    const badgeCls = !rt.enabled ? 'bg-warn' : (isUp ? 'bg-ok' : 'bg-err');
    const badgeTxt = !rt.enabled ? (lang==='en'?'Disabled':'متوقفة') : (isUp ? `127.0.0.1:${rt.listen_port}` : `OFF (${rt.listen_port})`);

    const div = document.createElement('div');
    div.className = 'rcard';
    div.innerHTML = `
      <div class="rhead">
        <b>${T('rTitle')} #${idx+1}</b>
        <span class="badge ${badgeCls}" id="rb_${idx}">${badgeTxt}</span>
        <span class="hint" id="rs_${idx}">${esc(sn.status)}</span>
        <label style="margin-inline-start:auto"><input type="checkbox" ${rt.enabled?'checked':''} onchange="upd(${idx},'enabled',this.checked)"> ${T('rEnabled')}</label>
        ${routes.length > 1 ? `<button class="danger sm" onclick="delRoute(${idx})">${T('rDel')}</button>` : ''}
      </div>
      <div class="row">
        <span>${T('rName')}</span>
        <input class="ltr" style="width:210px" value="${esc(rt.gate_queue_name)}" placeholder="DedupPrint" oninput="upd(${idx},'gate_queue_name',this.value)">
        <span>${T('rPort')}</span>
        <input type="text" inputmode="numeric" class="ltr" style="width:80px" value="${rt.listen_port}" oninput="upd(${idx},'listen_port',+this.value||9100)">
      </div>
      <div class="row">
        <span>${T('rSrc')}</span>
        <select style="min-width:230px" onchange="upd(${idx},'driver_source_printer',this.value)">${buildOpts(rt.driver_source_printer, T('rSrcPh'))}</select>
        <button class="pri sm" onclick="installRoute(${idx})">${T('rInstall')}</button>
      </div>
      <div class="row">
        <span>${T('rProto')}</span>
        <select onchange="updMode(${idx},this.value)">
          <option value="Raw"${mode==='Raw'?' selected':''}>RAW TCP (9100)</option>
          <option value="Lpr"${mode==='Lpr'?' selected':''}>LPR / LPD (515)</option>
          <option value="Ipp"${mode==='Ipp'?' selected':''}>IPP (631)</option>
          <option value="Windows"${mode==='Windows'?' selected':''}>Windows Printer</option>
        </select>
        ${net ? `<label><input type="checkbox" ${rt.fallback_enabled?'checked':''} onchange="upd(${idx},'fallback_enabled',this.checked);renderRoutes()"> ${T('rFb')}</label>` : ''}
      </div>
      ${net ? `
        <div class="row">
          <span>${T('rIp')}</span><input id="rip_${idx}" class="ltr" style="width:145px" placeholder="192.168.1.50" value="${esc(rt.printer_ip)}" oninput="upd(${idx},'printer_ip',this.value)" onchange="upd(${idx},'printer_ip',this.value)">
          <span>${T('rRawP')}</span><input type="text" inputmode="numeric" class="ltr" style="width:78px" value="${rt.printer_port}" oninput="upd(${idx},'printer_port',+this.value||9100)">
          <span>SNMP:</span><input class="ltr" style="width:85px" value="${esc(rt.snmp_community||'public')}" oninput="upd(${idx},'snmp_community',this.value)">
        </div>
        ${(mode==='Lpr'||fb) ? `<div class="row"><span>${T('rLprP')}</span><input type="text" inputmode="numeric" class="ltr" style="width:78px" value="${rt.lpr_port}" oninput="upd(${idx},'lpr_port',+this.value||515)"><span>${T('rLprQ')}</span><input class="ltr" style="width:110px" value="${esc(rt.lpr_queue||'lp')}" oninput="upd(${idx},'lpr_queue',this.value)"></div>` : ''}
        ${(mode==='Ipp'||fb) ? `<div class="row"><span>${T('rIppP')}</span><input type="text" inputmode="numeric" class="ltr" style="width:78px" value="${rt.ipp_port}" oninput="upd(${idx},'ipp_port',+this.value||631)"><span>${T('rIppPath')}</span><input class="ltr" style="width:150px" value="${esc(rt.ipp_path||'/ipp/print')}" oninput="upd(${idx},'ipp_path',this.value)"></div>` : ''}
      ` : `
        <div class="row">
          <span>${T('rWinT')}</span>
          <select style="min-width:250px" onchange="upd(${idx},'windows_printer_name',this.value)">${buildOpts(rt.windows_printer_name, T('rSrcPh'))}</select>
        </div>
      `}
      <div class="row">
        <button class="sm" onclick="testRoute(${idx})">${T('rTest')}</button>
        ${net ? `<button class="sm" onclick="testAllRoute(${idx})">${T('rTestAll')}</button>` : ''}
      </div>
    `;
    wrap.appendChild(div);
  });
}

let isDirty = false;
function markDirty(){
  isDirty = true;
  const bar = document.getElementById('unsavedBar');
  const btn = document.getElementById('btnSave');
  if(bar) bar.classList.remove('hidden');
  if(btn) btn.classList.add('btn-unsaved');
}
function clearDirty(){
  isDirty = false;
  const bar = document.getElementById('unsavedBar');
  const btn = document.getElementById('btnSave');
  if(bar) bar.classList.add('hidden');
  if(btn) btn.classList.remove('btn-unsaved');
}
function upd(idx, field, val){ routes[idx][field] = val; markDirty(); }
function updMode(idx, val){
  if(val==='Windows'){ routes[idx].target_mode='Windows'; routes[idx].protocol='Raw'; }
  else { routes[idx].target_mode='Ip'; routes[idx].protocol=val; }
  renderRoutes();
}
function addRoute(){
  const maxPort = routes.reduce((m,r)=>Math.max(m, +r.listen_port||9100), 9099);
  const nextNum = routes.length + 1;
  markDirty(); routes.push({
    id: 'route_' + Date.now() + '_' + nextNum,
    enabled: true,
    gate_queue_name: 'DedupPrint ' + nextNum,
    listen_port: Math.min(65535, maxPort + 1),
    driver_source_printer: routes[0]?.driver_source_printer || '',
    target_mode: 'Ip', printer_ip: '', printer_port: 9100, protocol: 'Raw',
    lpr_port: 515, lpr_queue: 'lp', ipp_port: 631, ipp_path: '/ipp/print',
    fallback_enabled: false, windows_printer_name: '', snmp_community: 'public'
  });
  renderRoutes();
}
function delRoute(idx){
  if(routes.length <= 1) return;
  askConfirm(T('rDel'), `${T('rDel')}: "${routes[idx].gate_queue_name}"?`, ()=>{ routes.splice(idx,1); markDirty(); renderRoutes(); }, true);
}

async function loadState(){
  const r=await api('/api/state'); if(!r.ok) return;
  const s=r.data.settings;
  if(s.lang && s.lang !== lang){ lang = s.lang; applyLang(); }
  routes = (s.routes && s.routes.length) ? s.routes : [];
  runningPorts = r.data.running_ports || [];
  routeSnmp = r.data.route_snmp || {};
  document.getElementById('cDedup').checked=s.dedup_enabled;
  document.getElementById('nCool').value=s.cooldown_minutes;
  document.getElementById('cSpool').checked=s.spooler_guard;
  document.getElementById('nSpool').value=s.spooler_max_age_minutes;
  document.getElementById('cToast').checked=s.toasts;
  document.getElementById('cAuto').checked=s.auto_start;
  document.getElementById('cDump').checked=s.dump_jobs;
  renderRoutes();
  applyLive(r.data);
}
function applyLive(d){
  runningPorts = d.running_ports || [];
  routeSnmp = d.route_snmp || {};
  const b=document.getElementById('banner');
  b.className='banner '+(d.banner_class||'b-ok'); b.textContent=d.banner_text;
  document.getElementById('snmpLine').textContent=d.snmp_status;
  document.getElementById('kValPrinted').textContent=d.settings?.total_printed ?? 0;
  document.getElementById('kValBlocked').textContent=d.settings?.total_blocked ?? 0;
  document.getElementById('kValLocks').textContent=d.active_locks ?? 0;
  const needsSetup = (d.settings?.routes||[]).every(r=>r.target_mode!=='Windows' && !(r.printer_ip||'').trim());
  document.getElementById('wizardBox').classList.toggle('hidden', !needsSetup);
  const tb=document.getElementById('taskBadge');
  if(tb){ tb.className='badge '+(d.task_installed?'bg-ok':'bg-warn'); tb.textContent=d.task_installed?T('taskOn'):T('taskOff'); }
  routes.forEach((rt, idx)=>{
    const bEl = document.getElementById('rb_'+idx);
    const sEl = document.getElementById('rs_'+idx);
    if(bEl){
      const isUp = runningPorts.includes(+rt.listen_port);
      bEl.className = 'badge ' + (!rt.enabled ? 'bg-warn' : (isUp ? 'bg-ok' : 'bg-err'));
      bEl.textContent = !rt.enabled ? (lang==='en'?'Disabled':'متوقفة') : (isUp ? `127.0.0.1:${rt.listen_port}` : `OFF (${rt.listen_port})`);
    }
    if(sEl){ sEl.textContent = (routeSnmp[rt.id]?.status) || '—'; }
  });
  const cb=document.getElementById('cbRecent'); const prev=cb.value; cb.innerHTML='';
  (d.recent||[]).forEach(j=>{const o=document.createElement('option');o.value=j.sha_key;o.textContent=`${j.time} | ${j.label} | ${j.size_kb}`;cb.appendChild(o);});
  if(prev) cb.value=prev;
}
async function refreshStatus(){
  const r=await api('/api/state'); if(r.ok) applyLive(r.data);
  if(!document.getElementById('tabLog').classList.contains('hidden')) loadLogs();
}
function readForm(){
  return {
    lang,
    routes: routes.map(r=>({
      ...r,
      gate_queue_name:(r.gate_queue_name||'').trim(),
      listen_port:+r.listen_port||9100,
      driver_source_printer:(r.driver_source_printer||'').trim(),
      printer_ip:(r.printer_ip||'').trim(),
      printer_port:+r.printer_port||9100,
      lpr_port:+r.lpr_port||515,
      lpr_queue:(r.lpr_queue||'lp').trim()||'lp',
      ipp_port:+r.ipp_port||631,
      ipp_path:(r.ipp_path||'/ipp/print').trim()||'/ipp/print',
      snmp_community:(r.snmp_community||'public').trim()||'public',
      windows_printer_name:(r.windows_printer_name||'').trim()
    })),
    dedup_enabled:document.getElementById('cDedup').checked,
    cooldown_minutes:+document.getElementById('nCool').value||60,
    spooler_guard:document.getElementById('cSpool').checked,
    spooler_max_age_minutes:+document.getElementById('nSpool').value||5,
    toasts:document.getElementById('cToast').checked,
    auto_start:document.getElementById('cAuto').checked,
    dump_jobs:document.getElementById('cDump').checked
  };
}
async function saveSettings(){
  const r=await api('/api/settings', readForm());
  toast(r.data.message||r.data.error, r.ok?'ok':'err');
  if(r.ok){ clearDirty(); loadState(); }
}
function liveIp(idx){
  const el = document.getElementById('rip_'+idx);
  const v = (el ? el.value : (routes[idx].printer_ip||'')).trim();
  routes[idx].printer_ip = v;
  return v;
}
async function testRoute(idx){
  liveIp(idx);
  const r=await api('/api/test-target', routes[idx]);
  showResultModal(T('rTest'), r.data.message||r.data.error);
}
async function testAllRoute(idx){
  const ip = liveIp(idx);
  const r=await api('/api/test-all', {ip, snmp_community:routes[idx].snmp_community||'public'});
  showResultModal(T('rTestAll'), r.data.message||r.data.error);
}
function installRoute(idx){
  const rt=routes[idx], gateName=(rt.gate_queue_name||'').trim(), src=(rt.driver_source_printer||'').trim(), port=+rt.listen_port||9100;
  if(!gateName){ toast(lang==='en'?'Enter virtual printer name first.':'يرجى إدخال اسم الطابعة الوهمية أولاً.','err'); return; }
  if(!src){ toast(lang==='en'?'Select a driver source printer first.':'يرجى اختيار الطابعة المصدر أولاً.','err'); return; }
  askConfirm(T('rInstall'), `UAC: "${gateName}" (127.0.0.1:${port}) ← "${src}"`, async ()=>{
    const r=await api('/api/install',{route_id:rt.id, gate_queue_name:gateName, listen_port:port, source_printer:src});
    toast(r.data.message||r.data.error, (r.data.message||'').startsWith('OK')?'ok':'err');
    await loadPrinters(); renderRoutes();
  });
}
function clearLocks(){
  askConfirm(T('clearLocks'), T('clearLocks')+'?', async ()=>{
    const r=await api('/api/clear-locks',{}); toast(r.data.message,'ok'); refreshStatus();
  });
}
function reprintSelected(){
  const k=document.getElementById('cbRecent').value;
  if(!k){ toast(lang==='en'?'No job selected.':'لا توجد ورقة محددة.','err'); return; }
  askConfirm(T('reprint'), T('reprint')+'?', async ()=>{
    const r=await api('/api/reprint',{sha_key:k}); toast(r.data.message||r.data.error, r.ok?'ok':'err');
  });
}
function installTask(){
  askConfirm(T('taskAdd'), T('hintTask'), async ()=>{
    const r=await api('/api/task/install',{});
    toast(r.data.message||r.data.error, (r.data.message||'').startsWith('OK')?'ok':'err');
    refreshStatus();
  });
}
function removeTask(){
  askConfirm(T('taskDel'), T('taskDel')+'?', async ()=>{
    const r=await api('/api/task/remove',{}); toast(r.data.message||r.data.error,'info'); refreshStatus();
  }, true);
}
function openPwdModal(){
  const html = `
    <div class="row"><input id="mCur" type="password" placeholder="${lang==='en'?'Current password':'كلمة المرور الحالية'}" style="width:100%"></div>
    <div class="row"><input id="mNew" type="password" placeholder="${lang==='en'?'New password (8+ chars)':'كلمة المرور الجديدة (8 أحرف على الأقل)'}" style="width:100%"></div>
    <div class="row"><input id="mCfg" type="password" placeholder="${lang==='en'?'Confirm new password':'تأكيد كلمة المرور الجديدة'}" style="width:100%"></div>
  `;
  openModal(T('chPwd'), html, [
    {text:T('cancel'), onClick:closeModal},
    {text:T('ok'), cls:'pri', onClick:async ()=>{
      const r=await api('/api/auth/change',{
        current:document.getElementById('mCur').value,
        new_password:document.getElementById('mNew').value,
        confirm:document.getElementById('mCfg').value
      });
      if(r.ok){ closeModal(); toast(r.data.message,'ok'); }
      else toast(r.data.error,'err');
    }}
  ]);
}
function exportConfig(){ window.open('/api/config/export', '_blank'); }
async function importConfig(inp){
  const f = inp.files?.[0]; inp.value=''; if(!f) return;
  const txt = await f.text();
  try {
    const obj = JSON.parse(txt);
    const r = await api('/api/config/import', obj);
    toast(r.data.message||r.data.error, r.ok?'ok':'err');
    if(r.ok) loadState();
  } catch { toast(lang==='en'?'Invalid JSON file.':'ملف JSON غير صالح.','err'); }
}
function factoryReset(){
  askConfirm(T('reset'), lang==='en'?'Wipe ALL settings, routes, locks, and admin password?':'مسح جميع الإعدادات والطابعات والأقفال وكلمة المرور والبدء من الصفر؟', async ()=>{
    const r=await api('/api/factory-reset',{});
    if(r.ok){ toast(r.data.message,'info'); setTimeout(()=>location.reload(), 900); }
    else toast(r.data.error,'err');
  }, true);
}
function exitApp(){
  askConfirm(T('exit'), T('exit')+'?', async ()=>{ await api('/api/exit',{}); window.close(); }, true);
}
function debLogs(){ clearTimeout(debT); debT=setTimeout(loadLogs, 250); }
async function loadLogs(){
  const s=encodeURIComponent(document.getElementById('fSrc').value), q=encodeURIComponent(document.getElementById('fQ').value);
  document.getElementById('dlCsv').href=`/api/export?csv=1&src=${s}&q=${q}`;
  document.getElementById('dlTxt').href=`/api/export?csv=0&src=${s}&q=${q}`;
  const r=await api(`/api/logs?src=${s}&q=${q}`); if(!r.ok) return;
  const tb=document.getElementById('logBody'); tb.innerHTML='';
  (r.data.items||[]).forEach(e=>{
    const tr=document.createElement('tr');
    if(e.message.startsWith('مرفوض')||e.message.startsWith('Blocked')) tr.className='dup';
    else if(e.message.includes('فشل')||e.message.includes('انقطاع')||e.message.includes('Paper Jam')||e.message.includes('تلاعب')||e.message.includes('failed')||e.message.includes('Offline')||e.message.includes('tampering')) tr.className='err';
    tr.innerHTML=`<td>${e.time}</td><td>[${e.source}]</td><td>${esc(e.message)}</td>`;
    tr.onclick=()=>{ navigator.clipboard?.writeText(`${e.time}\t[${e.source}]\t${e.message}`); toast(T('copied'),'info'); };
    tb.appendChild(tr);
  });
}
boot();

['cDedup','nCool','cSpool','nSpool','cToast','cAuto','cDump'].forEach(id=>{
  const el=document.getElementById(id);
  if(el){ el.addEventListener('change', markDirty); if(el.type==='text') el.addEventListener('input', markDirty); }
});
</script>
</body></html>"#;

#[derive(Deserialize)]
struct AuthReq { password: String, #[serde(default)] confirm: String }
#[derive(Deserialize)]
struct ChangePwdReq { current: String, new_password: String, confirm: String }
#[derive(Deserialize)]
struct IpReq { ip: String, #[serde(default)] snmp_community: String }
#[derive(Deserialize)]
struct ReprintReq { sha_key: String }
#[derive(Deserialize)]
struct LangReq { lang: String }
#[derive(Deserialize)]
struct InstallReq {
    #[serde(default)] route_id: String,
    #[serde(default)] gate_queue_name: String,
    #[serde(default)] listen_port: u16,
    #[serde(default)] source_printer: String,
}

pub fn start(gate: Arc<GateServer>, snmp: Arc<SnmpMonitor>, on_exit: Arc<dyn Fn() + Send + Sync>) -> u16 {
    let server = Server::http("127.0.0.1:0").expect("bind local web ui");
    let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(0);
    // session_token -> csrf_token
    let sessions: Arc<Mutex<HashMap<String, String>>> = Arc::new(Mutex::new(HashMap::new()));

    std::thread::spawn(move || {
        for req in server.incoming_requests() {
            handle_req(req, port, &gate, &snmp, &sessions, &on_exit);
        }
    });
    port
}

fn new_token() -> String {
    let mut b = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut b);
    let mut s = String::with_capacity(64);
    for x in b { use std::fmt::Write; let _ = write!(&mut s, "{:02x}", x); }
    s
}

fn header_val<'a>(req: &'a Request, name: &'static str) -> Option<&'a str> {
    for h in req.headers() {
        if h.field.equiv(name) {
            return Some(h.value.as_str());
        }
    }
    None
}

fn valid_host(req: &Request, ui_port: u16) -> bool {
    let expected = format!("127.0.0.1:{}", ui_port);
    match header_val(req, "Host") {
        Some(h) => h.trim().eq_ignore_ascii_case(&expected),
        None => false,
    }
}

fn session_csrf(req: &Request, sessions: &Mutex<HashMap<String, String>>) -> Option<String> {
    let cookie = header_val(req, "Cookie")?;
    for part in cookie.split(';') {
        if let Some(tok) = part.trim().strip_prefix("ib_sess=") {
            if let Some(csrf) = sessions.lock().unwrap().get(tok) {
                return Some(csrf.clone());
            }
        }
    }
    None
}

fn add_sec_headers<R: std::io::Read>(r: &mut Response<R>) {
    r.add_header(Header::from_bytes(&b"X-Frame-Options"[..], &b"DENY"[..]).unwrap());
    r.add_header(Header::from_bytes(&b"X-Content-Type-Options"[..], &b"nosniff"[..]).unwrap());
    r.add_header(Header::from_bytes(&b"Referrer-Policy"[..], &b"no-referrer"[..]).unwrap());
    r.add_header(Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap());
    r.add_header(Header::from_bytes(
        &b"Content-Security-Policy"[..],
        &b"default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'"[..],
    ).unwrap());
}

fn json_resp(status: u16, body: serde_json::Value, cookie: Option<&str>) -> Response<std::io::Cursor<Vec<u8>>> {
    let mut r = Response::from_string(body.to_string()).with_status_code(status);
    r.add_header(Header::from_bytes(&b"Content-Type"[..], &b"application/json; charset=utf-8"[..]).unwrap());
    add_sec_headers(&mut r);
    if let Some(c) = cookie {
        let val = format!("ib_sess={}; HttpOnly; SameSite=Strict; Path=/", c);
        r.add_header(Header::from_bytes(&b"Set-Cookie"[..], val.as_bytes()).unwrap());
    }
    r
}

fn read_body(req: &mut Request) -> String {
    let mut s = String::new();
    let _ = req.as_reader().read_to_string(&mut s);
    s
}

fn parse_query(url: &str, key: &str) -> String {
    let Some((_, q)) = url.split_once('?') else { return String::new() };
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key { return url_decode(v); }
        }
    }
    String::new()
}

fn url_decode(s: &str) -> String {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v); i += 3; continue;
            }
        } else if b[i] == b'+' {
            out.push(b' '); i += 1; continue;
        }
        out.push(b[i]); i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn validate_single_route(r: &mut PrinterRoute, all_gate_names_lower: &HashSet<String>) -> Result<(), String> {
    r.gate_queue_name = r.gate_queue_name.trim().to_string();
    r.driver_source_printer = r.driver_source_printer.trim().to_string();
    let tag = if r.gate_queue_name.is_empty() { "طابعة وهمية" } else { r.gate_queue_name.as_str() };
    if !settings::valid_gate_queue_name(&r.gate_queue_name) {
        return Err(format!("[{}]: اسم الطابعة الوهمية غير صالح (يُسمح بالأحرف الإنجليزية والأرقام والمسافة و . _ - بحد أقصى 64 حرفاً).", tag));
    }
    if r.listen_port == 0 {
        return Err(format!("[{}]: رقم المنفذ المحلي غير صالح.", r.gate_queue_name));
    }
    if r.use_windows_printer() {
        let wn = r.windows_printer_name.trim().to_lowercase();
        if all_gate_names_lower.contains(&wn) {
            return Err(format!("[{}]: لا يمكن اختيار إحدى الطابعات الوهمية كوجهة طباعة (حلقة مغلقة).", r.gate_queue_name));
        }
        crate::raw_printer::check_target(&r.windows_printer_name)
            .map_err(|e| format!("[{}]: {}", r.gate_queue_name, e))?;
    } else {
        let ip = settings::validate_ip_port(&r.printer_ip, r.printer_port)
            .map_err(|e| format!("[{}]: {}", r.gate_queue_name, e))?;
        let _ = settings::validate_ip_port(&ip, r.lpr_port)
            .map_err(|e| format!("[{}]: {}", r.gate_queue_name, e))?;
        let _ = settings::validate_ip_port(&ip, r.ipp_port)
            .map_err(|e| format!("[{}]: {}", r.gate_queue_name, e))?;
        if !crate::transport::valid_queue(&r.lpr_queue) {
            return Err(format!("[{}]: اسم طابور LPR غير صالح.", r.gate_queue_name));
        }
        if !crate::transport::valid_ipp_path(&r.ipp_path) {
            return Err(format!("[{}]: مسار IPP غير صالح (يجب أن يبدأ بـ /).", r.gate_queue_name));
        }
        r.printer_ip = ip;
    }
    Ok(())
}

fn validate_settings_payload(mut next: AppSettings) -> Result<AppSettings, String> {
    if next.routes.is_empty() {
        return Err("يجب وجود طابعة وهمية واحدة على الأقل.".into());
    }
    if next.routes.len() > 20 {
        return Err("الحد الأقصى هو 20 طابعة وهمية.".into());
    }
    let mut seen_names: HashSet<String> = HashSet::new();
    let mut seen_ports: HashSet<u16> = HashSet::new();
    for r in &next.routes {
        let low = r.gate_queue_name.trim().to_lowercase();
        if !seen_names.insert(low) {
            return Err(format!("يوجد تكرار في اسم الطابعة الوهمية: {}", r.gate_queue_name));
        }
        if !seen_ports.insert(r.listen_port) {
            return Err(format!("يوجد تكرار في المنفذ المحلي {} — يجب أن يكون لكل طابعة وهمية منفذ محلي مستقل.", r.listen_port));
        }
    }
    for r in &mut next.routes {
        validate_single_route(r, &seen_names)?;
    }
    next.ensure_routes();
    Ok(next)
}

fn handle_req(
    mut req: Request,
    ui_port: u16,
    gate: &Arc<GateServer>,
    snmp: &Arc<SnmpMonitor>,
    sessions: &Arc<Mutex<HashMap<String, String>>>,
    on_exit: &Arc<dyn Fn() + Send + Sync>,
) {
    if !valid_host(&req, ui_port) {
        let _ = req.respond(json_resp(403, serde_json::json!({"error":"Forbidden Host"}), None));
        return;
    }

    let url = req.url().to_string();
    let path = url.split('?').next().unwrap_or("/");
    let method = req.method().clone();

    if method == Method::Get && path == "/" {
        let mut r = Response::from_string(UI_HTML);
        r.add_header(Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..]).unwrap());
        add_sec_headers(&mut r);
        let _ = req.respond(r);
        return;
    }

    if path == "/api/auth/status" {
        let csrf = session_csrf(&req, sessions);
        let authed = csrf.is_some();
        let s = settings::get();
        let _ = req.respond(json_resp(200, serde_json::json!({
            "has_password": settings::has_password(),
            "authenticated": authed,
            "csrf_token": csrf.unwrap_or_default(),
            "lang": s.lang,
            "tamper_detected": settings::tamper_detected()
        }), None));
        return;
    }

    if method == Method::Post && path == "/api/auth/setup" {
        if settings::has_password() {
            let _ = req.respond(json_resp(403, serde_json::json!({"error":"تم تعيين كلمة المرور مسبقاً."}), None));
            return;
        }
        let body = read_body(&mut req);
        let Ok(p) = serde_json::from_str::<AuthReq>(&body) else {
            let _ = req.respond(json_resp(400, serde_json::json!({"error":"طلب غير صالح"}), None));
            return;
        };
        if p.password.chars().count() < 8 {
            let _ = req.respond(json_resp(400, serde_json::json!({"error":"كلمة المرور قصيرة (8 أحرف على الأقل)."}), None));
            return;
        }
        if p.password != p.confirm {
            let _ = req.respond(json_resp(400, serde_json::json!({"error":"التأكيد غير مطابق."}), None));
            return;
        }
        settings::clear_tamper_flag();
        settings::set_password(&p.password);
        settings::apply_auto_start(settings::get().auto_start);
        let tok = new_token();
        let csrf = new_token();
        sessions.lock().unwrap().insert(tok.clone(), csrf.clone());
        let _ = req.respond(json_resp(200, serde_json::json!({"ok":true, "csrf_token": csrf}), Some(&tok)));
        return;
    }

    if method == Method::Post && path == "/api/auth/login" {
        if let Some(rem) = settings::remaining_lock_secs() {
            let _ = req.respond(json_resp(429, serde_json::json!({"error": format!("تم قفل الدخول مؤقتاً. المتبقي {:02}:{:02}", rem / 60, rem % 60)}), None));
            return;
        }
        let body = read_body(&mut req);
        let Ok(p) = serde_json::from_str::<AuthReq>(&body) else {
            let _ = req.respond(json_resp(400, serde_json::json!({"error":"طلب غير صالح"}), None));
            return;
        };
        if settings::check_password(&p.password) {
            settings::record_login_success();
            let tok = new_token();
            let csrf = new_token();
            sessions.lock().unwrap().insert(tok.clone(), csrf.clone());
            let _ = req.respond(json_resp(200, serde_json::json!({"ok":true, "csrf_token": csrf}), Some(&tok)));
        } else {
            let locked = settings::record_login_failure();
            std::thread::sleep(std::time::Duration::from_millis(800));
            let msg = match locked {
                Some(m) => format!("كلمة المرور غير صحيحة. تم قفل الدخول لمدة {} دقيقة.", m),
                None => "كلمة المرور غير صحيحة.".into(),
            };
            let _ = req.respond(json_resp(401, serde_json::json!({"error": msg}), None));
        }
        return;
    }

    let Some(expected_csrf) = session_csrf(&req, sessions) else {
        let _ = req.respond(json_resp(401, serde_json::json!({"error":"يرجى تسجيل الدخول أولاً."}), None));
        return;
    };

    if method == Method::Post {
        let got_csrf = header_val(&req, "X-CSRF-Token").unwrap_or("");
        if got_csrf != expected_csrf {
            let _ = req.respond(json_resp(403, serde_json::json!({"error":"CSRF token mismatch"}), None));
            return;
        }
    }

    match (method, path) {
        (Method::Get, "/api/state") => {
            let mut s = settings::get();
            s.ensure_routes();
            s.pwd_hash.clear(); s.pwd_salt.clear();
            let rports = gate.running_ports();
            let enabled_count = s.routes.iter().filter(|r| r.enabled).count();
            let unconfigured = s.routes.iter().any(|r| r.enabled && !r.use_windows_printer() && r.printer_ip.trim().is_empty());
            let en = s.lang == "en";
            let (b_cls, b_txt) = if !gate.is_running() {
                ("b-err", if en { "🔴 No active print gates (check local ports)".into() } else { "🔴 لا توجد بوابة طباعة نشطة حالياً (تحقق من المنافذ المحلية)".into() })
            } else if unconfigured {
                ("b-warn", if en { format!("🟠 {}/{} gate(s) running — enter target printer IP and click Save", rports.len(), enabled_count) } else { format!("🟠 تعمل {}/{} بوابات — يرجى إدخال عنوان IP الطابعة وحفظ الإعدادات", rports.len(), enabled_count) })
            } else if !s.dedup_enabled {
                ("b-warn", if en { format!("🟠 {}/{} gate(s) running — Warning: Deduplication is OFF", rports.len(), enabled_count) } else { format!("🟠 تعمل {}/{} بوابات — تنبيه: منع التكرار متوقف حالياً", rports.len(), enabled_count) })
            } else if snmp.has_warning() {
                ("b-warn", if en { format!("🟠 {}/{} gate(s) running (Dedup ON) — Printer alert active", rports.len(), enabled_count) } else { format!("🟠 تعمل {}/{} بوابات ومنع التكرار مفعّل — يوجد تنبيه من إحدى الطابعات", rports.len(), enabled_count) })
            } else {
                ("b-ok", if en { format!("🟢 {}/{} gate(s) active | Deduplication ON ({} min)", rports.len(), enabled_count, s.cooldown_minutes) } else { format!("🟢 تعمل {}/{} بوابات بنجاح | منع التكرار مفعّل ({} دقيقة)", rports.len(), enabled_count, s.cooldown_minutes) })
            };
            let _ = req.respond(json_resp(200, serde_json::json!({
                "settings": s,
                "banner_class": b_cls,
                "banner_text": b_txt,
                "running_ports": rports,
                "route_snmp": snmp.route_statuses(),
                "snmp_status": snmp.status_text(),
                "active_locks": gate.active_locks(),
                "recent": gate.recent_jobs_info(),
                "task_installed": crate::spooler::is_scheduled_task_installed()
            }), None));
        }
        (Method::Get, "/api/printers") => {
            let _ = req.respond(json_resp(200, serde_json::json!({"printers": crate::raw_printer::installed()}), None));
        }
        (Method::Get, "/api/logs") => {
            let src = parse_query(&url, "src");
            let q = parse_query(&url, "q");
            let items = crate::log::snapshot(if src.is_empty() { None } else { Some(&src) }, if q.is_empty() { None } else { Some(&q) });
            let _ = req.respond(json_resp(200, serde_json::json!({"items": items}), None));
        }
        (Method::Get, "/api/export") => {
            let csv = parse_query(&url, "csv") == "1";
            let src = parse_query(&url, "src");
            let q = parse_query(&url, "q");
            let data = crate::log::export_text(csv, if src.is_empty() { None } else { Some(&src) }, if q.is_empty() { None } else { Some(&q) });
            let mut r = Response::from_string(data);
            let ct = if csv { "text/csv; charset=utf-8" } else { "text/plain; charset=utf-8" };
            let cd = if csv { "attachment; filename=\"DedupPrint_Logs.csv\"" } else { "attachment; filename=\"DedupPrint_Logs.txt\"" };
            r.add_header(Header::from_bytes(&b"Content-Type"[..], ct.as_bytes()).unwrap());
            r.add_header(Header::from_bytes(&b"Content-Disposition"[..], cd.as_bytes()).unwrap());
            add_sec_headers(&mut r);
            let _ = req.respond(r);
        }
        (Method::Get, "/api/config/export") => {
            let mut s = settings::get();
            s.pwd_hash.clear(); s.pwd_salt.clear();
            let txt = serde_json::to_string_pretty(&s).unwrap_or_else(|_| "{}".into());
            let mut r = Response::from_string(txt);
            r.add_header(Header::from_bytes(&b"Content-Type"[..], &b"application/json; charset=utf-8"[..]).unwrap());
            r.add_header(Header::from_bytes(&b"Content-Disposition"[..], &b"attachment; filename=\"DedupPrint_Config.json\""[..]).unwrap());
            add_sec_headers(&mut r);
            let _ = req.respond(r);
        }
        (Method::Post, "/api/config/import") => {
            let body = read_body(&mut req);
            let Ok(mut next) = serde_json::from_str::<AppSettings>(&body) else {
                let _ = req.respond(json_resp(400, serde_json::json!({"error":"ملف إعدادات غير صالح"}), None));
                return;
            };
            let cur = settings::get();
            next.pwd_hash = cur.pwd_hash; next.pwd_salt = cur.pwd_salt; next.pwd_iter = cur.pwd_iter;
            next.total_printed = cur.total_printed; next.total_blocked = cur.total_blocked;
            match validate_settings_payload(next) {
                Ok(valid) => {
                    settings::set_and_save(valid);
                    crate::log::add_bi("GATE", "تم استيراد ملف الإعدادات وحفظه بتوقيع أمني جديد.", "Imported configuration and sealed with new security signature.");
                    let _ = req.respond(json_resp(200, serde_json::json!({"message":"تم استيراد الإعدادات بنجاح."}), None));
                }
                Err(e) => { let _ = req.respond(json_resp(400, serde_json::json!({"error": e}), None)); }
            }
        }
        (Method::Post, "/api/lang") => {
            let body = read_body(&mut req);
            if let Ok(lr) = serde_json::from_str::<LangReq>(&body) {
                let mut s = settings::get();
                s.lang = if lr.lang == "en" { "en".into() } else { "ar".into() };
                settings::set_and_save(s);
            }
            let _ = req.respond(json_resp(200, serde_json::json!({"ok":true}), None));
        }
        (Method::Post, "/api/test-target") => {
            let body = read_body(&mut req);
            let Ok(mut route) = serde_json::from_str::<PrinterRoute>(&body) else {
                let _ = req.respond(json_resp(400, serde_json::json!({"error":"بيانات الطابعة غير صالحة"}), None));
                return;
            };
            let gates: HashSet<String> = settings::get().all_gate_names_lower().into_iter().collect();
            match validate_single_route(&mut route, &gates) {
                Ok(()) => { let _ = req.respond(json_resp(200, serde_json::json!({"message": crate::snmp::test_route(&route)}), None)); }
                Err(e) => { let _ = req.respond(json_resp(400, serde_json::json!({"error": e}), None)); }
            }
        }
        (Method::Post, "/api/test-all") => {
            let body = read_body(&mut req);
            let req_ip = serde_json::from_str::<IpReq>(&body).unwrap_or(IpReq { ip: String::new(), snmp_community: "public".into() });
            let _ = req.respond(json_resp(200, serde_json::json!({"message": crate::transport::test_all_ports(&req_ip.ip, &req_ip.snmp_community)}), None));
        }
        (Method::Post, "/api/settings") => {
            let body = read_body(&mut req);
            let Ok(mut next) = serde_json::from_str::<AppSettings>(&body) else {
                let _ = req.respond(json_resp(400, serde_json::json!({"error":"بيانات غير صالحة"}), None));
                return;
            };
            let cur = settings::get();
            next.pwd_hash = cur.pwd_hash; next.pwd_salt = cur.pwd_salt; next.pwd_iter = cur.pwd_iter;
            next.snmp_interval_sec = cur.snmp_interval_sec;
            next.total_printed = cur.total_printed; next.total_blocked = cur.total_blocked;
            match validate_settings_payload(next) {
                Ok(valid) => {
                    let count = valid.routes.len();
                    let dedup = if valid.dedup_enabled { format!("{} د", valid.cooldown_minutes) } else { "متوقف".into() };
                    let dedup_en = if valid.dedup_enabled { format!("{}m", valid.cooldown_minutes) } else { "OFF".into() };
                    let auto = valid.auto_start;
                    settings::set_and_save(valid);
                    settings::apply_auto_start(auto);
                    crate::log::add_bi("GATE", &format!("تم حفظ الإعدادات | عدد الطابعات الوهمية: {} | منع التكرار: {}", count, dedup), &format!("Settings saved | Virtual printers: {} | Dedup: {}", count, dedup_en));
                    let msg = if settings::is_en() { "All settings saved successfully." } else { "تم حفظ جميع الإعدادات بنجاح." };
                    let _ = req.respond(json_resp(200, serde_json::json!({"message": msg}), None));
                }
                Err(e) => { let _ = req.respond(json_resp(400, serde_json::json!({"error": e}), None)); }
            }
        }
        (Method::Post, "/api/clear-locks") => {
            gate.clear_locks();
            let msg = if settings::is_en() { "All active locks cleared." } else { "تم مسح كل الأقفال النشطة." };
            let _ = req.respond(json_resp(200, serde_json::json!({"message": msg}), None));
        }
        (Method::Post, "/api/reprint") => {
            let body = read_body(&mut req);
            let key = serde_json::from_str::<ReprintReq>(&body).map(|x| x.sha_key).unwrap_or_default();
            let _ = req.respond(json_resp(200, serde_json::json!({"message": gate.reprint_job(&key)}), None));
        }
        (Method::Post, "/api/task/install") => {
            let msg = crate::spooler::install_scheduled_task();
            let _ = req.respond(json_resp(200, serde_json::json!({"message": msg}), None));
        }
        (Method::Post, "/api/task/remove") => {
            let msg = crate::spooler::remove_scheduled_task();
            let _ = req.respond(json_resp(200, serde_json::json!({"message": msg}), None));
        }
        (Method::Post, "/api/install") => {
            let body = read_body(&mut req);
            let req_data = serde_json::from_str::<InstallReq>(&body).unwrap_or(InstallReq {
                route_id: String::new(), gate_queue_name: String::new(), listen_port: 9100, source_printer: String::new(),
            });
            let rid = if req_data.route_id.trim().is_empty() { None } else { Some(req_data.route_id.as_str()) };
            let msg = crate::spooler::install_virtual_printer(rid, &req_data.gate_queue_name, req_data.listen_port, &req_data.source_printer);
            let _ = req.respond(json_resp(200, serde_json::json!({"message": msg}), None));
        }
        (Method::Post, "/api/auth/change") => {
            let body = read_body(&mut req);
            let Ok(r) = serde_json::from_str::<ChangePwdReq>(&body) else {
                let _ = req.respond(json_resp(400, serde_json::json!({"error":"طلب غير صالح"}), None));
                return;
            };
            if !settings::check_password(&r.current) {
                let _ = req.respond(json_resp(400, serde_json::json!({"error":"كلمة المرور الحالية غير صحيحة."}), None));
                return;
            }
            if r.new_password.chars().count() < 8 {
                let _ = req.respond(json_resp(400, serde_json::json!({"error":"كلمة المرور الجديدة قصيرة (8 أحرف على الأقل)."}), None));
                return;
            }
            if r.new_password != r.confirm {
                let _ = req.respond(json_resp(400, serde_json::json!({"error":"التأكيد غير مطابق."}), None));
                return;
            }
            settings::set_password(&r.new_password);
            let msg = if settings::is_en() { "Password changed successfully." } else { "تم تغيير كلمة المرور." };
            let _ = req.respond(json_resp(200, serde_json::json!({"message": msg}), None));
        }
        (Method::Post, "/api/factory-reset") => {
            gate.clear_locks();
            settings::factory_reset_disk();
            sessions.lock().unwrap().clear();
            crate::log::add_bi("GATE", "تم تنفيذ إعادة ضبط المصنع ومسح جميع الإعدادات.", "Factory reset executed — all settings wiped.");
            let _ = req.respond(json_resp(200, serde_json::json!({"message":"تم مسح جميع الإعدادات وإعادة الضبط للمصنع."}), None));
        }
        (Method::Post, "/api/exit") => {
            let _ = req.respond(json_resp(200, serde_json::json!({"ok":true}), None));
            let cb = Arc::clone(on_exit);
            std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(200)); cb(); });
        }
        _ => { let _ = req.respond(json_resp(404, serde_json::json!({"error":"not found"}), None)); }
    }
}
