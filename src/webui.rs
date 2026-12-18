use base64::{engine::general_purpose::STANDARD as B64, Engine};
use crate::gate::GateServer;
use crate::settings::{self, AppSettings, PrinterRoute};
use crate::snmp::SnmpMonitor;
use rand::RngCore;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Method, Request, Response, Server};

const UI_HTML: &str = r##"<!DOCTYPE html>
<html lang="ar" dir="rtl">
<head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>DedupPrint</title>
<style>
:root{
  --bg:#f1f5f9;--card:#ffffff;--ink:#0f172a;--muted:#475569;--subtle:#64748b;
  --pri:#1d4ed8;--pri-h:#1e40af;--pri-soft:#eff6ff;--pri-bd:#bfdbfe;
  --ok:#15803d;--ok-bg:#dcfce7;--warn:#b45309;--warn-bg:#fef3c7;
  --err:#dc2626;--err-dark:#b91c1c;--err-bg:#fef2f2;--err-bd:#fca5a5;
  --bd:#e2e8f0;--bd-strong:#cbd5e1;--radius:12px;--shadow:0 1px 3px rgba(15,23,42,.06),0 1px 2px rgba(15,23,42,.04);
}
*{box-sizing:border-box;font-family:'Segoe UI',system-ui,-apple-system,Tahoma,sans-serif}
body{margin:0;background:var(--bg);color:var(--ink);font-size:14px;line-height:1.45}
.wrap{max-width:1120px;margin:0 auto;padding:16px}
.topbar{background:var(--card);border:1px solid var(--bd);border-radius:var(--radius);padding:12px 16px;margin-bottom:14px;display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap;box-shadow:var(--shadow)}
.brand{display:flex;align-items:center;gap:10px;font-size:18px;font-weight:800;color:var(--ink);letter-spacing:-.2px}
.brand-icon{width:32px;height:32px;border-radius:9px;background:linear-gradient(135deg,#2563eb,#1e40af);display:flex;align-items:center;justify-content:center;color:#fff;flex-shrink:0}
.top-actions{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.tabs{display:flex;gap:6px;background:var(--card);border:1px solid var(--bd);border-radius:var(--radius);padding:6px;margin-bottom:14px;flex-wrap:wrap;box-shadow:var(--shadow)}
.tab{flex:1;min-width:140px;padding:9px 14px;border:none;background:transparent;border-radius:9px;cursor:pointer;font-weight:700;font-size:13.5px;color:var(--muted);transition:all .15s;text-align:center}
.tab:hover{background:#f8fafc;color:var(--ink)}
.tab.active{background:var(--pri);color:#fff;box-shadow:0 2px 6px rgba(29,78,216,.25)}
.tab.active:hover:not(:disabled){background:var(--pri-h);color:#fff}
.card{background:var(--card);border:1px solid var(--bd);border-radius:var(--radius);padding:16px 18px;margin-bottom:14px;box-shadow:var(--shadow)}
.card-title{font-size:15px;font-weight:800;margin:0 0 12px 0;display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap}
.card-sub{font-size:12.5px;color:var(--muted);margin:-6px 0 12px 0}
.rcard{background:#f8fafc;border:1.5px solid var(--bd-strong);border-radius:12px;padding:15px;margin:12px 0;transition:border-color .15s}
.rcard.has-ip-alert{border-color:var(--err-bd);background:#fffafa}
.rhead{display:flex;flex-wrap:wrap;gap:8px;align-items:center;justify-content:space-between;border-bottom:1px solid var(--bd);padding-bottom:10px;margin-bottom:12px}
.rhead-group{display:flex;flex-wrap:wrap;gap:8px;align-items:center}
.grid-4{display:grid;grid-template-columns:2fr 1fr 1fr 1.2fr;gap:10px;margin-bottom:10px}
.grid-ip{display:grid;grid-template-columns:2fr 1.1fr .8fr 1.1fr;gap:10px;margin-bottom:10px}
.grid-drv{display:grid;grid-template-columns:2fr 1.1fr auto;gap:10px;align-items:end}
@media(max-width:780px){.grid-4,.grid-ip,.grid-drv{grid-template-columns:1fr 1fr}}
.kpis{display:grid;grid-template-columns:repeat(auto-fit,minmax(195px,1fr));gap:12px;margin-bottom:14px}
.kpi{background:var(--card);border:1px solid var(--bd);border-radius:var(--radius);padding:14px 16px;box-shadow:var(--shadow)}
.kpi .kl{font-size:12px;color:var(--muted);font-weight:700}
.kpi .kv{font-size:24px;font-weight:800;margin-top:4px;color:var(--ink)}
.kpi.k-ok .kv{color:var(--ok)} .kpi.k-pri .kv{color:var(--pri)} .kpi.k-warn .kv{color:var(--warn)}
.banner{padding:11px 15px;border-radius:10px;font-weight:700;margin-bottom:12px;font-size:13.5px;display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap}
.b-ok{background:var(--ok-bg);color:var(--ok);border:1px solid #bbf7d0}
.b-warn{background:var(--warn-bg);color:var(--warn);border:1px solid #fde68a}
.b-err{background:var(--err-bg);color:var(--err-dark);border:1px solid var(--err-bd)}
.sticky-dirty{position:sticky;top:8px;z-index:50;background:var(--err-bg);border:2px solid var(--err);color:var(--err-dark);border-radius:11px;padding:10px 14px;margin-bottom:12px;display:none;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;box-shadow:0 8px 20px rgba(220,38,38,.18)}
.sticky-dirty.show{display:flex}
.pulse-dot{width:10px;height:10px;border-radius:50%;background:var(--err);display:inline-block;animation:pulse 1.4s infinite}
@keyframes pulse{0%,100%{opacity:1;transform:scale(1)}50%{opacity:.45;transform:scale(1.2)}}
.wizard{background:var(--pri-soft);border:1px solid var(--pri-bd);border-radius:10px;padding:12px 15px;margin-bottom:12px;font-size:13px;color:#1e3a8a}
.row{display:flex;flex-wrap:wrap;gap:10px;align-items:center;margin:8px 0}
.field{display:flex;flex-direction:column;gap:4px;min-width:0}
.field label{font-size:12px;font-weight:700;color:var(--muted);display:flex;align-items:center;gap:6px;flex-wrap:wrap;white-space:nowrap}
input,select{width:100%;padding:8px 10px;border:1.5px solid var(--bd-strong);border-radius:8px;font-size:13.5px;background:#fff;color:var(--ink);transition:border-color .15s,box-shadow .15s,background .15s}
input:focus,select:focus{outline:none;border-color:var(--pri);box-shadow:0 0 0 3px rgba(29,78,216,.12)}
input[type=checkbox]{width:16px;height:16px;accent-color:var(--pri);cursor:pointer;flex-shrink:0}
input.num-ltr{direction:ltr;text-align:left;font-variant-numeric:tabular-nums}
input.ip-alert{border:2px solid var(--err)!important;background:var(--err-bg)!important;box-shadow:0 0 0 3px rgba(220,38,38,.14)!important}
.pill-err{display:inline-flex;align-items:center;padding:1px 7px;border-radius:999px;font-size:11px;font-weight:800;background:var(--err);color:#fff}
.badge{display:inline-flex;align-items:center;padding:3px 9px;border-radius:999px;font-size:11.5px;font-weight:700;white-space:nowrap}
.bg-ok{background:var(--ok-bg);color:var(--ok)}
.bg-warn{background:var(--warn-bg);color:var(--warn)}
.bg-err{background:#fee2e2;color:var(--err-dark)}
.bg-muted{background:#e2e8f0;color:#334155}
.bg-pri{background:var(--pri-soft);color:var(--pri)}
button{padding:8px 14px;border:1px solid var(--bd-strong);background:#fff;color:var(--ink);border-radius:8px;cursor:pointer;font-weight:700;font-size:13px;transition:all .15s;display:inline-flex;align-items:center;justify-content:center;gap:6px;white-space:nowrap}
button:hover:not(:disabled){background:#f8fafc;border-color:#94a3b8}
button:disabled{opacity:.6;cursor:wait}
button.pri{background:var(--pri);color:#fff;border-color:var(--pri)}
button.pri:hover:not(:disabled){background:var(--pri-h)}
button.danger{background:var(--err);color:#fff;border-color:var(--err)}
button.danger:hover:not(:disabled){background:var(--err-dark)}
button.ok-btn{background:var(--ok);color:#fff;border-color:var(--ok)}
button.ok-btn:hover:not(:disabled){background:#166534}
button.warn-btn{background:#d97706;color:#fff;border-color:#d97706}
button.warn-btn:hover:not(:disabled){background:#b45309}
button.sm{padding:6px 11px;font-size:12px}
button.dirty-btn{background:var(--err)!important;border-color:var(--err)!important;color:#fff!important;box-shadow:0 4px 12px rgba(220,38,38,.3)}
.spin{width:13px;height:13px;border:2px solid currentColor;border-top-color:transparent;border-radius:50%;display:inline-block;animation:rot .7s linear infinite}
@keyframes rot{to{transform:rotate(360deg)}}
.pill-group{display:inline-flex;gap:4px;background:#f1f5f9;padding:4px;border-radius:9px;border:1px solid var(--bd);flex-wrap:wrap}
.pill-btn{border:none;background:transparent;padding:5px 11px;border-radius:7px;font-size:12px;font-weight:700;color:var(--muted);cursor:pointer}
.pill-btn:hover:not(:disabled){background:#e2e8f0;color:var(--ink);border-color:transparent}
.pill-btn.active{background:var(--pri);color:#fff}
.pill-btn.active:hover:not(:disabled){background:var(--pri-h);color:#fff;border-color:transparent}
.table-wrap{overflow-x:auto;border:1px solid var(--bd);border-radius:10px}
table{width:100%;border-collapse:collapse;font-size:13px}
th,td{padding:9px 12px;border-bottom:1px solid var(--bd);text-align:start;vertical-align:middle}
th{background:#f8fafc;font-weight:800;color:var(--muted);font-size:12px;white-space:nowrap}
tr:last-child td{border-bottom:none}
tbody tr.clickable:hover{background:#f8fafc;cursor:pointer}
tr.log-dup td{background:#fefce8}
tr.log-err td{background:#fef2f2}
tr.log-ok td{background:#f0fdf4}
.dropzone{border:2px dashed var(--bd-strong);border-radius:11px;padding:20px;text-align:center;background:#f8fafc;cursor:pointer;transition:all .15s;margin-bottom:12px}
.dropzone:hover,.dropzone.drag{border-color:var(--pri);background:var(--pri-soft)}
.chart-box{width:100%;overflow-x:auto;padding:8px 0}
.chart-legend{display:flex;gap:16px;align-items:center;justify-content:center;font-size:12.5px;font-weight:700;margin-top:6px}
.legend-dot{width:11px;height:11px;border-radius:3px;display:inline-block}
.driver-chips{display:flex;flex-wrap:wrap;gap:6px;max-height:190px;overflow-y:auto;padding:4px 0}
.driver-chip{background:#f1f5f9;border:1px solid var(--bd);border-radius:7px;padding:5px 10px;font-size:12px;color:#334155}
.auth-wrap{max-width:420px;margin:64px auto}
.modal-bg{position:fixed;inset:0;background:rgba(15,23,42,.52);backdrop-filter:blur(2px);display:none;align-items:center;justify-content:center;z-index:200;padding:16px}
.modal-bg.show{display:flex}
.modal{background:#fff;border-radius:16px;padding:22px;max-width:460px;width:100%;box-shadow:0 24px 48px rgba(15,23,42,.26);border:1px solid var(--bd)}
.modal-head{display:flex;align-items:center;gap:12px;margin-bottom:10px}
.modal-ico{width:38px;height:38px;border-radius:10px;display:flex;align-items:center;justify-content:center;flex-shrink:0}
.modal-ico.warn{background:#fee2e2;color:var(--err)}
.modal-ico.pri{background:var(--pri-soft);color:var(--pri)}
.modal h3{margin:0;font-size:16px;font-weight:800;color:var(--ink)}
.modal p{margin:0 0 14px 0;color:var(--muted);font-size:13.5px;line-height:1.55}
.modal-actions{display:flex;gap:8px;justify-content:flex-end;margin-top:16px}
.toasts{position:fixed;bottom:16px;inset-inline-end:16px;z-index:300;display:flex;flex-direction:column;gap:8px;max-width:380px}
.toast{padding:11px 14px;border-radius:10px;color:#fff;font-weight:700;font-size:13px;box-shadow:0 10px 25px rgba(15,23,42,.2);animation:fadeIn .18s ease}
.t-ok{background:#15803d} .t-err{background:#dc2626} .t-info{background:#1e293b}
@keyframes fadeIn{from{opacity:0;transform:translateY(8px)}to{opacity:1;transform:none}}
.hide{display:none!important}
.mono{font-family:Consolas,Menlo,monospace;font-size:12.5px}
.check-lbl{display:inline-flex;align-items:center;gap:7px;cursor:pointer;font-weight:600;font-size:13px;white-space:nowrap}
.g-bar{display:flex;flex-wrap:wrap;gap:14px;align-items:flex-end}
</style>
</head>
<body>
<div class="wrap">

  <!-- AUTH SCREEN -->
  <div id="authView" class="auth-wrap hide">
    <div class="card">
      <div class="brand" style="justify-content:center;margin-bottom:14px">
        <div class="brand-icon">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><path d="m9 12 2 2 4-4"/></svg>
        </div>
        <span>DedupPrint</span>
      </div>
      <div id="tamperBanner" class="banner b-err hide"></div>
      <h3 id="authTitle" style="margin:0 0 6px 0;text-align:center"></h3>
      <p id="authSub" style="margin:0 0 14px 0;text-align:center;color:var(--muted);font-size:13px"></p>
      <div class="field" style="margin-bottom:10px">
        <label id="lPwd"></label>
        <input id="inPwd" type="password" autocomplete="current-password">
      </div>
      <div id="confirmBox" class="field hide" style="margin-bottom:10px">
        <label id="lPwd2"></label>
        <input id="inPwd2" type="password" autocomplete="new-password">
      </div>
      <div id="authErr" class="banner b-err hide" style="margin:8px 0"></div>
      <button id="btnAuth" class="pri" style="width:100%;padding:10px" onclick="submitAuth()"></button>
      <div style="text-align:center;margin-top:12px">
        <button class="sm" onclick="toggleLang()">EN / عربي</button>
      </div>
    </div>
  </div>

  <!-- MAIN APP -->
  <div id="appView" class="hide">
    <div class="topbar">
      <div class="brand">
        <div class="brand-icon">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><path d="m9 12 2 2 4-4"/></svg>
        </div>
        <span>DedupPrint</span>
      </div>
      <div class="top-actions">
        <button class="sm" onclick="toggleLang()" id="btnLang">EN / عربي</button>
        <button class="sm" onclick="openPwdModal()" id="btnChgPwd"></button>
        <button class="sm danger" onclick="exitApp()" id="btnExit"></button>
      </div>
    </div>

    <div class="tabs">
      <button class="tab active" id="tabBtn-control" onclick="switchTab('control')"></button>
      <button class="tab" id="tabBtn-drivers" onclick="switchTab('drivers')"></button>
      <button class="tab" id="tabBtn-analytics" onclick="switchTab('analytics')"></button>
      <button class="tab" id="tabBtn-logs" onclick="switchTab('logs')"></button>
    </div>

    <!-- TAB 1: CONTROL PANEL -->
    <div id="tab-control">
      <div id="stickyDirty" class="sticky-dirty">
        <div style="display:flex;align-items:center;gap:8px;font-weight:800">
          <span class="pulse-dot"></span>
          <span id="stickyDirtyTxt"></span>
        </div>
        <button class="danger" onclick="saveSettings()" id="btnStickySave"></button>
      </div>

      <div id="statusBanner" class="banner b-ok"></div>

      <div class="kpis">
        <div class="kpi k-pri"><div class="kl" id="kLblPrinted"></div><div class="kv num-ltr" id="kValPrinted">0</div></div>
        <div class="kpi k-ok"><div class="kl" id="kLblBlocked"></div><div class="kv num-ltr" id="kValBlocked">0</div></div>
        <div class="kpi"><div class="kl" id="kLblGates"></div><div class="kv num-ltr" id="kValGates">0/0</div></div>
      </div>

      <div id="wizardBox" class="wizard hide"></div>

      <!-- Global Protection & Cooldown -->
      <div class="card">
        <div class="card-title"><span id="tGlobal"></span></div>
        <div class="g-bar">
          <label class="check-lbl" style="padding-bottom:8px"><input type="checkbox" id="cDedup"> <span id="lDedup"></span></label>
          <div class="field" style="width:155px">
            <label id="lCoolGlobal"></label>
            <input type="text" inputmode="numeric" lang="en" dir="ltr" id="nCool" class="num-ltr" value="60">
          </div>
          <button class="sm" onclick="applyCooldownToAll()" id="btnApplyCoolAll"></button>
          <div style="flex:1"></div>
          <label class="check-lbl" style="padding-bottom:8px"><input type="checkbox" id="cSpool"> <span id="lSpool"></span></label>
          <div class="field" style="width:82px">
            <input type="text" inputmode="numeric" lang="en" dir="ltr" id="nSpool" class="num-ltr" value="10">
          </div>
        </div>
        <div class="row" style="margin-top:12px;padding-top:12px;border-top:1px solid var(--bd);justify-content:space-between">
          <div class="row" style="margin:0;gap:16px">
            <label class="check-lbl"><input type="checkbox" id="cToast"> <span id="lToast"></span></label>
            <label class="check-lbl"><input type="checkbox" id="cAuto"> <span id="lAuto"></span></label>
            <label class="check-lbl"><input type="checkbox" id="cDump"> <span id="lDump"></span></label>
          </div>
          <div class="row" style="margin:0">
            <button class="sm" onclick="toggleTask(this)" id="btnTask"></button>
            <span id="taskBadge" class="badge bg-muted"></span>
          </div>
        </div>
      </div>

      <!-- Virtual Printers (Gates) -->
      <div class="card">
        <div class="card-title">
          <span id="tRoutes"></span>
          <button class="pri sm" onclick="addRoute()" id="btnAddRoute"></button>
        </div>
        <div id="routesList"></div>
        <div class="row" style="justify-content:flex-end;margin-top:14px;padding-top:12px;border-top:1px solid var(--bd)">
          <button class="pri" id="btnSaveMain" onclick="saveSettings()" style="padding:10px 22px"></button>
        </div>
      </div>

      <!-- Active Locks & Recent Jobs -->
      <div class="card">
        <div class="card-title">
          <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
            <span id="tRecent"></span>
            <span id="locksBadge" class="badge bg-warn">0</span>
          </div>
          <button class="sm warn-btn" onclick="clearLocks()" id="btnClearLocks"></button>
        </div>
        <div class="table-wrap">
          <table>
            <thead><tr><th id="thRecTime"></th><th id="thRecGate"></th><th id="thRecStatus"></th><th id="thRecAct"></th></tr></thead>
            <tbody id="recentBody"></tbody>
          </table>
        </div>
      </div>

      <!-- Maintenance -->
      <div class="card">
        <div class="card-title"><span id="tMaint"></span></div>
        <div class="row">
          <button class="sm" onclick="exportConfig()" id="btnExpCfg"></button>
          <button class="sm" onclick="document.getElementById('cfgFile').click()" id="btnImpCfg"></button>
          <input type="file" id="cfgFile" accept=".json" class="hide" onchange="importConfig(this)">
          <button class="sm danger" onclick="factoryReset()" id="btnReset"></button>
        </div>
      </div>
    </div>

    <!-- TAB 2: DRIVERS & ANTI-BYPASS -->
    <div id="tab-drivers" class="hide">
      <div class="card">
        <div class="card-title">
          <span id="tShield"></span>
          <button class="sm" onclick="loadDriversTab()" id="btnRefShield"></button>
        </div>
        <div class="card-sub" id="subShield"></div>
        <div class="table-wrap">
          <table>
            <thead><tr><th id="thDpName"></th><th id="thDpDrv"></th><th id="thDpPort"></th><th id="thDpStat"></th><th id="thDpAct"></th></tr></thead>
            <tbody id="directPrintersBody"></tbody>
          </table>
        </div>
      </div>

      <div class="card">
        <div class="card-title"><span id="tVault"></span></div>
        <div class="card-sub" id="subVault"></div>
        <div id="dropZone" class="dropzone" onclick="document.getElementById('drvFile').click()">
          <div style="font-weight:800;font-size:14px;color:var(--pri)" id="dzTitle"></div>
          <div style="font-size:12px;color:var(--muted);margin-top:4px" id="dzSub"></div>
          <input type="file" id="drvFile" accept=".inf,.zip,.ppd" class="hide" onchange="uploadDriverFile(this.files[0])">
        </div>
        <div class="table-wrap">
          <table>
            <thead><tr><th id="thVfName"></th><th id="thVfType"></th><th id="thVfSize"></th><th id="thVfAct"></th></tr></thead>
            <tbody id="vaultBody"></tbody>
          </table>
        </div>
      </div>

      <div class="card">
        <div class="card-title"><span id="tOsDrv"></span><span class="badge bg-pri" id="osDrvCount">0</span></div>
        <div class="row"><input id="osDrvFilter" style="max-width:300px" oninput="renderOsDrivers()"></div>
        <div id="osDrvList" class="driver-chips"></div>
      </div>
    </div>

    <!-- TAB 3: ANALYTICS & SAVINGS -->
    <div id="tab-analytics" class="hide">
      <div class="card">
        <div class="g-bar" style="justify-content:space-between">
          <div class="g-bar">
            <div class="field" style="width:140px">
              <label id="lAnMonth"></label>
              <select id="selMonth" onchange="renderAnalytics()"></select>
            </div>
            <div class="field" style="width:170px">
              <label id="lAnGate"></label>
              <select id="selGate" onchange="renderAnalytics()"></select>
            </div>
            <div class="field" style="width:115px">
              <label id="lAnCostBw"></label>
              <input type="text" inputmode="decimal" lang="en" dir="ltr" id="inCostBw" class="num-ltr">
            </div>
            <div class="field" style="width:115px">
              <label id="lAnCostClr"></label>
              <input type="text" inputmode="decimal" lang="en" dir="ltr" id="inCostClr" class="num-ltr">
            </div>
            <div class="field" style="width:95px">
              <label id="lAnCurr"></label>
              <input type="text" id="inCurrency" maxlength="12">
            </div>
            <button class="pri sm" onclick="saveAnalyticsPrefs()" id="btnSaveAn"></button>
          </div>
          <button class="ok-btn sm" onclick="openExportModal()" id="btnExpAnCsv"></button>
        </div>
      </div>

      <div class="kpis">
        <div class="kpi k-pri"><div class="kl" id="akLblPrinted"></div><div class="kv num-ltr" id="akValPrinted">0</div></div>
        <div class="kpi k-ok"><div class="kl" id="akLblBlocked"></div><div class="kv num-ltr" id="akValBlocked">0</div></div>
        <div class="kpi"><div class="kl" id="akLblSpent"></div><div class="kv" id="akValSpent">0.00</div></div>
        <div class="kpi k-warn"><div class="kl" id="akLblMoney"></div><div class="kv" id="akValMoney">0.00</div></div>
      </div>

      <div class="card">
        <div class="card-title"><span id="tAnChart"></span><span id="chartScopeBadge" class="badge bg-pri"></span></div>
        <div id="chartBox" class="chart-box"></div>
        <div class="chart-legend">
          <span><span class="legend-dot" style="background:#2563eb"></span> <span id="legPrinted"></span></span>
          <span><span class="legend-dot" style="background:#10b981"></span> <span id="legBlocked"></span></span>
        </div>
      </div>

      <div class="card">
        <div class="card-title"><span id="tAnTable"></span></div>
        <div class="table-wrap">
          <table>
            <thead><tr><th id="thAnGate"></th><th id="thAnType"></th><th id="thAnPr"></th><th id="thAnBl"></th><th id="thAnSpent"></th><th id="thAnSav"></th></tr></thead>
            <tbody id="anTableBody"></tbody>
          </table>
        </div>
      </div>
    </div>

    <!-- TAB 4: EVENT LOGS -->
    <div id="tab-logs" class="hide">
      <div class="card">
        <div class="row" style="justify-content:space-between">
          <div class="row" style="margin:0">
            <input id="fQ" style="width:230px" oninput="debLogs()">
            <div class="pill-group" id="srcPills">
              <button class="pill-btn active" data-src="" onclick="setLogSrc('')" id="pAll"></button>
              <button class="pill-btn" data-src="GATE" onclick="setLogSrc('GATE')" id="pGate"></button>
              <button class="pill-btn" data-src="SNMP" onclick="setLogSrc('SNMP')" id="pSnmp"></button>
              <button class="pill-btn" data-src="SPOOLER" onclick="setLogSrc('SPOOLER')" id="pSpool"></button>
            </div>
          </div>
          <div class="row" style="margin:0">
            <button class="sm" onclick="loadLogs()" id="btnRefLogs"></button>
            <button class="sm" type="button" onclick="downloadLogs(false)" id="btnExpTxt"></button>
            <button class="sm pri" type="button" onclick="downloadLogs(true)" id="btnExpCsv"></button>
          </div>
        </div>
        <div class="card-sub" style="margin-top:6px" id="logHint"></div>
        <div class="table-wrap">
          <table>
            <thead><tr><th id="thLgTime"></th><th id="thLgSrc"></th><th id="thLgStat"></th><th id="thLgMsg"></th></tr></thead>
            <tbody id="logBody"></tbody>
          </table>
        </div>
      </div>
    </div>
  </div>
</div>

<!-- CONFIRM MODAL -->
<div id="confirmModal" class="modal-bg">
  <div class="modal">
    <div class="modal-head">
      <div id="cmIcon" class="modal-ico warn">
        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"/><line x1="12" y1="9" x2="12" y2="13"/><line x1="12" y1="17" x2="12.01" y2="17"/></svg>
      </div>
      <h3 id="cmTitle"></h3>
    </div>
    <p id="cmMsg"></p>
    <div class="modal-actions">
      <button onclick="closeConfirm()" id="cmCancel"></button>
      <button id="cmOk" class="pri"></button>
    </div>
  </div>
</div>

<!-- EXPORT ANALYTICS MODAL -->
<div id="exportModal" class="modal-bg">
  <div class="modal">
    <div class="modal-head">
      <div class="modal-ico pri">
        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>
      </div>
      <h3 id="emTitle"></h3>
    </div>
    <div class="row" style="gap:10px">
      <div class="field" style="flex:1">
        <label id="emFromLbl"></label>
        <input type="date" id="emFrom" class="num-ltr" lang="en" dir="ltr">
      </div>
      <div class="field" style="flex:1">
        <label id="emToLbl"></label>
        <input type="date" id="emTo" class="num-ltr" lang="en" dir="ltr">
      </div>
    </div>
    <div class="field" style="margin-top:8px">
      <label id="emNameLbl"></label>
      <input type="text" id="emName">
    </div>
    <div class="modal-actions">
      <button onclick="closeExportModal()" id="emCancel"></button>
      <button class="ok-btn" onclick="runAnalyticsExport()" id="emDownload"></button>
    </div>
  </div>
</div>

<!-- CHANGE PASSWORD MODAL -->
<div id="pwdModal" class="modal-bg">
  <div class="modal">
    <div class="modal-head">
      <div class="modal-ico pri">
        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>
      </div>
      <h3 id="pmTitle"></h3>
    </div>
    <div class="field" style="margin-bottom:8px"><label id="pmCurLbl"></label><input type="password" id="pmCur"></div>
    <div class="field" style="margin-bottom:8px"><label id="pmNewLbl"></label><input type="password" id="pmNew"></div>
    <div class="field"><label id="pmNew2Lbl"></label><input type="password" id="pmNew2"></div>
    <div class="modal-actions">
      <button onclick="closePwdModal()" id="pmCancel"></button>
      <button class="pri" onclick="submitChangePwd()" id="pmSave"></button>
    </div>
  </div>
</div>

<div id="toasts" class="toasts"></div>

<script>
let lang = 'ar', csrf = '', hasPwd = false, dirty = false, activeTab = 'control';
let state = null, routes = [], savedRoutes = [], printers = [], vaultDrivers = [], osDrivers = [], directPrinters = [], analyticsData = null;
let logSrc = '', debT = null, confirmCb = null;

function normDigits(s){
  return String(s ?? '').replace(/[\u0660-\u0669]/g, c => String.fromCharCode(48 + c.charCodeAt(0) - 0x0660))
    .replace(/[\u06F0-\u06F9]/g, c => String.fromCharCode(48 + c.charCodeAt(0) - 0x06F0));
}
function parseIntClean(v, fb=0){ const n = parseInt(normDigits(v).replace(/[^0-9]/g,''), 10); return Number.isFinite(n) ? n : fb; }
function parseFloatClean(v, fb=0){ const n = parseFloat(normDigits(v).replace(/[^0-9.]/g,'')); return Number.isFinite(n) ? n : fb; }
function cleanMsg(s){ return String(s||'').replace(/^OK:\s*/i, ''); }

const I18N = {
  ar: {
    setupTitle:'إعداد كلمة مرور المسؤول', setupSub:'للمرة الأولى: عيّن كلمة مرور قوية (8 أحرف على الأقل) لحماية الإعدادات.',
    loginTitle:'تسجيل الدخول إلى DedupPrint', loginSub:'أدخل كلمة مرور المسؤول للمتابعة.',
    pwd:'كلمة المرور', pwd2:'تأكيد كلمة المرور', login:'دخول', setup:'حفظ والبدء',
    chgPwd:'تغيير كلمة المرور', exit:'إغلاق', cancel:'إلغاء', confirm:'تأكيد', save:'حفظ الإعدادات',
    tabControl:'لوحة التحكم', tabDrivers:'التعريفات ومنع الالتفاف', tabAnalytics:'التحليلات والتوفير', tabLogs:'سجل الأحداث',
    dirtyMsg:'يوجد تعديلات غير محفوظة — اضغط حفظ الإعدادات لتطبيقها فوراً',
    printed:'وظائف مطبوعة', blocked:'تكرارات محظورة', gates:'البوابات النشطة',
    wizard:'<b>خطوة سريعة:</b> أدخل عنوان IP الطابعة الحقيقية في الحقل المحدد بالأحمر أدناه ثم اضغط <b>حفظ الإعدادات</b>.',
    global:'إعدادات الحماية والمنع العامة', dedup:'تفعيل منع تكرار الطباعة', coolGlobal:'فترة المنع الافتراضية (دقيقة)',
    applyAll:'تطبيق على الكل', spool:'حماية الطابور (دقيقة)', toast:'إشعارات النظام', auto:'تشغيل مع النظام', dump:'حفظ نسخ خام للفحص',
    clearLocks:'مسح كل الأقفال النشطة', locksCount:'الأقفال النشطة:',
    taskInst:'تثبيت جدولة البدء (Task Scheduler)', taskRem:'إزالة جدولة البدء', taskOn:'الجدولة مثبّتة', taskOff:'غير مثبّتة',
    routes:'الطابعات الوهمية (البوابات)', addRoute:'+ إضافة طابعة وهمية',
    enabled:'مفعّلة', gateName:'اسم الطابعة الوهمية', localPort:'المنفذ المحلي',
    mode:'وضع التوجيه', modeIp:'عنوان IP شبكي', modeWin:'طابعة نظام (OS)',
    printerIp:'عنوان IP الطابعة', reqPill:'مطلوب', unsavedPill:'غير محفوظ',
    proto:'البروتوكول', port:'المنفذ', coolGate:'فترة المنع (0 = الافتراضي)',
    printType:'نوع الطابعة', typeBw:'أبيض وأسود', typeColor:'ألوان',
    drvSrc:'مصدر التعريف', grpOsDrv:'تعريفات النظام المثبّتة', grpVault:'مخزن التعريفات', grpPrinters:'الطابعات المثبّتة',
    winPrn:'طابعة النظام المستهدفة', snmp:'SNMP Community', fallback:'تشغيل المسار الاحتياطي',
    instPrn:'تثبيت الطابعة الوهمية', testTarget:'اختبار الاتصال', testAll:'فحص المنافذ', remove:'حذف',
    running:'تعمل', stopped:'متوقفة', working:'جاري التنفيذ...',
    recent:'أحدث عمليات الطباعة', recTime:'الوقت', recGate:'المستند / البوابة', recStat:'الحجم', recAct:'إجراء',
    reprint:'إعادة طباعة مرة واحدة', unlockOne:'فك الحظر', noRecent:'لا توجد عمليات طباعة حديثة بعد.',
    maint:'النسخ الاحتياطي والصيانة', expCfg:'تصدير الإعدادات', impCfg:'استيراد الإعدادات', reset:'إعادة ضبط المصنع',
    shield:'درع منع الالتفاف (إخفاء الطابعة المباشرة)', shieldSub:'أخفِ الطابعة المباشرة عن الموظفين لإجبارهم على الطباعة عبر بوابات DedupPrint، مع إمكانية الاستعادة بضغطة واحدة.',
    ref:'تحديث', dpName:'اسم الطابعة', dpDrv:'التعريف', dpPort:'المنفذ / URI', dpStat:'الحالة', dpAct:'إجراء',
    vis:'ظاهرة للموظفين', hid:'مخفية (محمية)', hideBtn:'إخفاء الطابعة المباشرة', restBtn:'استعادة الطابور',
    hiding:'جاري الإخفاء...', restoring:'جاري الاستعادة...', noDirect:'لم يتم العثور على طابعات مباشرة إضافية.',
    vault:'مخزن التعريفات (Driver Vault)', vaultSub:'ارفع تعريفات الشركة المصنّعة (.inf / .zip / .ppd) لاستخدامها عند تثبيت الطابعات الوهمية حتى بعد إخفاء الطابعة الأصلية.',
    dzTitle:'اسحب ملف التعريف هنا أو اضغط للاختيار', dzSub:'الصيغ المدعومة: .inf, .zip, .ppd (بحد أقصى 25 ميجابايت)',
    vfName:'اسم الملف', vfType:'النوع', vfSize:'الحجم', vfAct:'إجراء', del:'حذف', noVault:'لا توجد ملفات تعريف محفوظة بعد.',
    osDrv:'تعريفات النظام المثبّتة', filterDrv:'ابحث في تعريفات النظام...',
    anMonth:'الشهر', allMonths:'كل الأشهر', anGate:'نطاق العرض', allGates:'الكل (عام)',
    anCostBw:'ورقة أبيض وأسود', anCostClr:'ورقة ألوان', anCurr:'العملة', saveAn:'حفظ التكلفة', expAnCsv:'تصدير تقرير Excel (.xlsx)',
    akPrinted:'إجمالي المطبوع', akBlocked:'التكرارات المحظورة', akSpent:'إجمالي المصروف', akMoney:'إجمالي التوفير المالي',
    anChart:'المقارنة الشهرية (مطبوع مقابل موفّر)', legPr:'مطبوع', legBl:'محظور (موفّر)',
    anTable:'التفصيل حسب كل طابعة', thGate:'البوابة / الطابعة', thType:'النوع', thSpent:'المصروف', thSav:'التوفير', total:'الإجمالي العام', noAn:'لا توجد بيانات تحليلات بعد.',
    emTitle:'تصدير تقرير التحليلات (Excel)', emFrom:'بداية الفترة (من تاريخ)', emTo:'نهاية الفترة (إلى تاريخ)', emName:'اسم الملف', emDl:'تنزيل ملف Excel',
    searchLogs:'ابحث في السجلات...', all:'الكل', pGate:'البوابة', pSnmp:'الطابعة SNMP', pSpool:'الطابور',
    expTxt:'تصدير نص TXT', expCsv:'تصدير Excel (.xlsx)', logHint:'اضغط على أي صف لنسخه إلى الحافظة.',
    lgTime:'الوقت', lgSrc:'المصدر', lgStat:'الحالة', lgMsg:'الرسالة',
    stOk:'مطبوع', stSucc:'ناجح', stDup:'محظور', stErr:'تنبيه', stInfo:'معلومة',
    copied:'تم النسخ إلى الحافظة.', appliedAll:'تم توحيد فترة المنع على جميع البوابات — اضغط حفظ الإعدادات.',
    curPwd:'كلمة المرور الحالية', newPwd:'كلمة المرور الجديدة (8+ أحرف)', newPwd2:'تأكيد كلمة المرور الجديدة',
    tamper:'⚠️ تم اكتشاف تعديل يدوي في ملفات الإعدادات — تم مسح الإعدادات تلقائياً حمايةً للنظام.',
    confirmDelFile: f => `هل تريد حذف ملف التعريف «<bdi dir="ltr">${esc(f)}</bdi>» من مخزن التعريفات؟`,
    confirmHidePrn: p => `هل تريد إخفاء الطابعة المباشرة «<bdi dir="ltr">${esc(p)}</bdi>» عن الموظفين؟ يمكنك استعادتها لاحقاً بضغطة واحدة.`,
    confirmReset: 'هل تريد مسح جميع الإعدادات والطابعات والأقفال وكلمة المرور والبدء من الصفر؟',
    confirmExit: 'هل تريد إغلاق DedupPrint الآن؟'
  },
  en: {
    setupTitle:'Set Admin Password', setupSub:'First run: set a strong password (min 8 chars) to protect settings.',
    loginTitle:'Sign in to DedupPrint', loginSub:'Enter your administrator password to continue.',
    pwd:'Password', pwd2:'Confirm Password', login:'Sign In', setup:'Save & Start',
    chgPwd:'Change Password', exit:'Exit', cancel:'Cancel', confirm:'Confirm', save:'Save Settings',
    tabControl:'Control Panel', tabDrivers:'Drivers & Anti-Bypass', tabAnalytics:'Analytics & Savings', tabLogs:'Event Logs',
    dirtyMsg:'You have unsaved changes — click Save Settings to apply immediately',
    printed:'Printed Jobs', blocked:'Duplicates Blocked', gates:'Active Gates',
    wizard:'<b>Quick Step:</b> Enter your physical printer IP in the red-highlighted field below, then click <b>Save Settings</b>.',
    global:'Global Protection & Cooldown', dedup:'Enable Print Deduplication', coolGlobal:'Default Cooldown (min)',
    applyAll:'Apply Cooldown to All', spool:'Spooler Guard (min)', toast:'System Notifications', auto:'Launch on Startup', dump:'Save Raw Debug Dumps',
    clearLocks:'Clear All Active Locks', locksCount:'Active Locks:',
    taskInst:'Install Startup Task (Task Scheduler)', taskRem:'Remove Startup Task', taskOn:'Task Installed', taskOff:'Not Installed',
    routes:'Virtual Printers (Gates)', addRoute:'+ Add Virtual Printer',
    enabled:'Enabled', gateName:'Virtual Printer Name', localPort:'Local Port',
    mode:'Target Mode', modeIp:'Network IP', modeWin:'OS Printer',
    printerIp:'Printer IP', reqPill:'Required', unsavedPill:'Unsaved',
    proto:'Protocol', port:'Port', coolGate:'Gate Cooldown (0 = default)',
    printType:'Printer Type', typeBw:'B&W', typeColor:'Color',
    drvSrc:'Driver Source', grpOsDrv:'Installed OS Drivers', grpVault:'Driver Vault', grpPrinters:'Installed Printers',
    winPrn:'Target OS Printer', snmp:'SNMP Community', fallback:'Enable Protocol Fallback',
    instPrn:'Install Virtual Printer', testTarget:'Test Target', testAll:'Test All Ports', remove:'Remove',
    running:'Running', stopped:'Stopped', working:'Working...',
    recent:'Recent Print Jobs', recTime:'Time', recGate:'Job / Gate', recStat:'Size', recAct:'Action',
    reprint:'Reprint Once', unlockOne:'Unlock', noRecent:'No recent print jobs yet.',
    maint:'Backup & Maintenance', expCfg:'Export Config', impCfg:'Import Config', reset:'Factory Reset',
    shield:'Anti-Bypass Shield (Hide Direct Printer)', shieldSub:'Hide direct physical printer queues from staff to enforce DedupPrint routing, with 1-click restoration.',
    ref:'Refresh', dpName:'Printer Name', dpDrv:'Driver', dpPort:'Port / URI', dpStat:'Status', dpAct:'Action',
    vis:'Visible to Staff', hid:'Hidden (Protected)', hideBtn:'Hide Direct Printer', restBtn:'Restore Queue',
    hiding:'Hiding...', restoring:'Restoring...', noDirect:'No additional direct printers detected.',
    vault:'Driver Vault', vaultSub:'Upload vendor driver files (.inf / .zip / .ppd) for installing virtual printers even after hiding direct queues.',
    dzTitle:'Drag & drop driver file here or click to browse', dzSub:'Supported: .inf, .zip, .ppd (max 25 MB)',
    vfName:'Filename', vfType:'Type', vfSize:'Size', vfAct:'Action', del:'Delete', noVault:'No vault drivers uploaded yet.',
    osDrv:'Installed OS Drivers', filterDrv:'Filter installed OS drivers...',
    anMonth:'Month', allMonths:'All Months', anGate:'View Scope', allGates:'All Printers (Overall)',
    anCostBw:'B&W Sheet Cost', anCostClr:'Color Sheet Cost', anCurr:'Currency', saveAn:'Save Cost', expAnCsv:'Export Excel (.xlsx)',
    akPrinted:'Total Printed', akBlocked:'Duplicates Blocked', akSpent:'Total Spent', akMoney:'Total Money Saved',
    anChart:'Monthly Comparison (Printed vs Blocked)', legPr:'Printed', legBl:'Blocked (Saved)',
    anTable:'Breakdown by Printer', thGate:'Gate / Printer', thType:'Type', thSpent:'Spent', thSav:'Saved', total:'Grand Total', noAn:'No analytics data yet.',
    emTitle:'Export Analytics Report (Excel)', emFrom:'Start Date (From)', emTo:'End Date (To)', emName:'Filename', emDl:'Download Excel',
    searchLogs:'Search logs...', all:'All', pGate:'GATE', pSnmp:'SNMP', pSpool:'SPOOLER',
    expTxt:'Export TXT', expCsv:'Export Excel (.xlsx)', logHint:'Click any row to copy to clipboard.',
    lgTime:'Time', lgSrc:'Source', lgStat:'Status', lgMsg:'Message',
    stOk:'Printed', stSucc:'Success', stDup:'Blocked', stErr:'Alert', stInfo:'Info',
    copied:'Copied to clipboard.', appliedAll:'Cooldown applied to all gates — click Save Settings.',
    curPwd:'Current Password', newPwd:'New Password (8+ chars)', newPwd2:'Confirm New Password',
    tamper:'⚠️ Manual settings tampering detected — configuration was reset to factory defaults.',
    confirmDelFile: f => `Remove driver &ldquo;<bdi dir="ltr">${esc(f)}</bdi>&rdquo; from Driver Vault?`,
    confirmHidePrn: p => `Hide direct printer &ldquo;<bdi dir="ltr">${esc(p)}</bdi>&rdquo; from staff? You can restore it anytime in one click.`,
    confirmReset: 'Wipe ALL settings, routes, locks, and admin password and start fresh?',
    confirmExit: 'Exit DedupPrint now?'
  }
};
const T = k => (I18N[lang]||I18N.ar)[k] || k;
const esc = s => String(s??'').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));

async function api(url, body){
  const opt = body !== undefined
    ? { method:'POST', headers:{'Content-Type':'application/json','X-CSRF-Token':csrf}, body:JSON.stringify(body) }
    : { method:'GET' };
  const res = await fetch(url, opt);
  let data = {};
  try { data = await res.json(); } catch {}
  return { ok: res.ok, status: res.status, data };
}

async function downloadFile(url, fallbackName){
  try {
    const res = await fetch(url);
    if(!res.ok){ toast('Download failed','err'); return; }
    const blob = await res.blob();
    const cd = res.headers.get('Content-Disposition') || '';
    const m = cd.match(/filename="([^"]+)"/);
    const fname = fallbackName || (m ? m[1] : 'download.csv');
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = fname;
    document.body.appendChild(a);
    a.click();
    setTimeout(()=>{ URL.revokeObjectURL(a.href); a.remove(); }, 400);
  } catch { toast('Download failed','err'); }
}

function toast(msg, kind='info'){
  const box = document.getElementById('toasts');
  const d = document.createElement('div');
  d.className = 'toast ' + (kind==='ok'?'t-ok':kind==='err'?'t-err':'t-info');
  d.textContent = cleanMsg(msg);
  box.appendChild(d);
  setTimeout(()=>{ d.remove(); }, 3800);
}

function askConfirm(title, msg, cb, isDanger=false){
  document.getElementById('cmTitle').textContent = title;
  document.getElementById('cmMsg').innerHTML = msg;
  document.getElementById('cmCancel').textContent = T('cancel');
  const ok = document.getElementById('cmOk');
  ok.textContent = T('confirm');
  ok.className = isDanger ? 'danger' : 'pri';
  document.getElementById('cmIcon').className = 'modal-ico ' + (isDanger ? 'warn' : 'pri');
  confirmCb = cb;
  document.getElementById('confirmModal').classList.add('show');
}
function closeConfirm(){ document.getElementById('confirmModal').classList.remove('show'); confirmCb = null; }
document.getElementById('cmOk').onclick = () => { const fn = confirmCb; closeConfirm(); if(fn) fn(); };

function setBtnLoading(btn, label){
  if(!btn) return ()=>{};
  const prev = btn.innerHTML;
  btn.disabled = true;
  btn.innerHTML = `<span class="spin"></span> ${esc(label)}`;
  return ()=>{ btn.disabled = false; btn.innerHTML = prev; };
}

function applyLang(){
  document.documentElement.lang = lang;
  document.documentElement.dir = lang === 'en' ? 'ltr' : 'rtl';
  const set = (id, k) => { const el = document.getElementById(id); if(el) el.textContent = T(k); };
  set('btnChgPwd','chgPwd'); set('btnExit','exit');
  set('tabBtn-control','tabControl'); set('tabBtn-drivers','tabDrivers'); set('tabBtn-analytics','tabAnalytics'); set('tabBtn-logs','tabLogs');
  set('stickyDirtyTxt','dirtyMsg'); set('btnStickySave','save'); set('btnSaveMain','save');
  set('kLblPrinted','printed'); set('kLblBlocked','blocked'); set('kLblGates','gates');
  set('tGlobal','global'); set('lDedup','dedup'); set('lCoolGlobal','coolGlobal'); set('btnApplyCoolAll','applyAll');
  set('lSpool','spool'); set('lToast','toast'); set('lAuto','auto'); set('lDump','dump'); set('btnClearLocks','clearLocks');
  set('tRoutes','routes'); set('btnAddRoute','addRoute');
  set('tRecent','recent'); set('thRecTime','recTime'); set('thRecGate','recGate'); set('thRecStatus','recStat'); set('thRecAct','recAct');
  set('tMaint','maint'); set('btnExpCfg','expCfg'); set('btnImpCfg','impCfg'); set('btnReset','reset');
  set('tShield','shield'); set('subShield','shieldSub'); set('btnRefShield','ref');
  set('thDpName','dpName'); set('thDpDrv','dpDrv'); set('thDpPort','dpPort'); set('thDpStat','dpStat'); set('thDpAct','dpAct');
  set('tVault','vault'); set('subVault','vaultSub'); set('dzTitle','dzTitle'); set('dzSub','dzSub');
  set('thVfName','vfName'); set('thVfType','vfType'); set('thVfSize','vfSize'); set('thVfAct','vfAct');
  set('tOsDrv','osDrv');
  const of = document.getElementById('osDrvFilter'); if(of) of.placeholder = T('filterDrv');
  set('lAnMonth','anMonth'); set('lAnGate','anGate'); set('lAnCostBw','anCostBw'); set('lAnCostClr','anCostClr');
  set('lAnCurr','anCurr'); set('btnSaveAn','saveAn'); set('btnExpAnCsv','expAnCsv');
  set('akLblPrinted','akPrinted'); set('akLblBlocked','akBlocked'); set('akLblSpent','akSpent'); set('akLblMoney','akMoney');
  set('tAnChart','anChart'); set('legPrinted','legPr'); set('legBlocked','legBl');
  set('tAnTable','anTable'); set('thAnGate','thGate'); set('thAnType','thType'); set('thAnPr','akPrinted'); set('thAnBl','akBlocked'); set('thAnSpent','thSpent'); set('thAnSav','thSav');
  set('emTitle','emTitle'); set('emFromLbl','emFrom'); set('emToLbl','emTo'); set('emNameLbl','emName'); set('emCancel','cancel'); set('emDownload','emDl');
  const fq = document.getElementById('fQ'); if(fq) fq.placeholder = T('searchLogs');
  set('pAll','all'); set('pGate','pGate'); set('pSnmp','pSnmp'); set('pSpool','pSpool');
  set('btnRefLogs','ref'); set('btnExpTxt','expTxt'); set('btnExpCsv','expCsv'); set('logHint','logHint');
  set('thLgTime','lgTime'); set('thLgSrc','lgSrc'); set('thLgStat','lgStat'); set('thLgMsg','lgMsg');
  set('lPwd','pwd'); set('lPwd2','pwd2');
  set('pmTitle','chgPwd'); set('pmCurLbl','curPwd'); set('pmNewLbl','newPwd'); set('pmNew2Lbl','newPwd2'); set('pmCancel','cancel'); set('pmSave','save');
  document.getElementById('authTitle').textContent = hasPwd ? T('loginTitle') : T('setupTitle');
  document.getElementById('authSub').textContent = hasPwd ? T('loginSub') : T('setupSub');
  document.getElementById('btnAuth').textContent = hasPwd ? T('login') : T('setup');
  document.getElementById('tamperBanner').textContent = T('tamper');
  document.getElementById('wizardBox').innerHTML = T('wizard');
  if(state){ renderRoutes(); renderRecent(); updateTaskUi(); updateLocksBadge(); }
  if(activeTab==='drivers') renderDriversUi();
  if(activeTab==='analytics'){ populateAnalyticsDropdowns(); renderAnalytics(); }
  if(activeTab==='logs') loadLogs();
}

async function toggleLang(){
  lang = lang === 'en' ? 'ar' : 'en';
  applyLang();
  if(csrf){
    await api('/api/lang', { lang });
    if(state) await loadState();
    if(activeTab==='logs') await loadLogs();
  }
}

async function boot(){
  const r = await api('/api/auth/status');
  if(!r.ok) return;
  lang = r.data.lang === 'en' ? 'en' : 'ar';
  hasPwd = !!r.data.has_password;
  if(r.data.tamper_detected) document.getElementById('tamperBanner').classList.remove('hide');
  applyLang();
  if(r.data.authenticated){
    csrf = r.data.csrf_token || '';
    showApp();
  } else {
    document.getElementById('authView').classList.remove('hide');
    document.getElementById('confirmBox').classList.toggle('hide', hasPwd);
    document.getElementById('inPwd').focus();
  }
}

async function submitAuth(){
  const password = document.getElementById('inPwd').value;
  const confirm = document.getElementById('inPwd2').value;
  const url = hasPwd ? '/api/auth/login' : '/api/auth/setup';
  const r = await api(url, { password, confirm });
  const err = document.getElementById('authErr');
  if(r.ok){
    err.classList.add('hide');
    csrf = r.data.csrf_token || '';
    document.getElementById('authView').classList.add('hide');
    showApp();
  } else {
    err.textContent = r.data.error || 'Error';
    err.classList.remove('hide');
  }
}
document.getElementById('inPwd').addEventListener('keydown', e=>{ if(e.key==='Enter') submitAuth(); });
document.getElementById('inPwd2').addEventListener('keydown', e=>{ if(e.key==='Enter') submitAuth(); });

async function showApp(){
  document.getElementById('appView').classList.remove('hide');
  await Promise.all([loadPrinters(), loadDriversData(), loadState()]);
  setInterval(()=>{ if(activeTab==='control' && !dirty) loadState(); }, 7000);
}

function switchTab(name){
  activeTab = name;
  ['control','drivers','analytics','logs'].forEach(t=>{
    document.getElementById('tab-'+t).classList.toggle('hide', t!==name);
    document.getElementById('tabBtn-'+t).classList.toggle('active', t===name);
  });
  if(name==='drivers') loadDriversTab();
  if(name==='analytics') loadAnalytics();
  if(name==='logs') loadLogs();
}

function setDirty(v){
  dirty = v;
  document.getElementById('stickyDirty').classList.toggle('show', v);
  document.getElementById('btnSaveMain').classList.toggle('dirty-btn', v);
}
function markDirty(){ setDirty(true); }

async function loadPrinters(){
  const r = await api('/api/printers');
  if(r.ok) printers = r.data.printers || [];
}
async function loadDriversData(){
  const r = await api('/api/drivers');
  if(r.ok){
    vaultDrivers = r.data.vault || [];
    osDrivers = r.data.os_drivers || [];
  }
}

function updateLocksBadge(){
  const n = state?.active_locks || 0;
  const el = document.getElementById('locksBadge');
  if(el){
    el.textContent = `${T('locksCount')} ${n}`;
    el.className = 'badge ' + (n > 0 ? 'bg-warn' : 'bg-muted');
  }
}

async function loadState(){
  const r = await api('/api/state');
  if(!r.ok) return;
  state = r.data;
  const s = state.settings;
  routes = JSON.parse(JSON.stringify(s.routes || []));
  savedRoutes = JSON.parse(JSON.stringify(s.routes || []));
  setDirty(false);

  const b = document.getElementById('statusBanner');
  b.className = 'banner ' + (state.banner_class || 'b-ok');
  b.textContent = state.banner_text || '';

  document.getElementById('kValPrinted').textContent = s.total_printed || 0;
  document.getElementById('kValBlocked').textContent = s.total_blocked || 0;
  const enCnt = routes.filter(x=>x.enabled).length;
  document.getElementById('kValGates').textContent = `${(state.running_ports||[]).length}/${enCnt}`;

  const needsIp = routes.some(x=>x.enabled && x.target_mode !== 'Windows' && !(x.printer_ip||'').trim());
  document.getElementById('wizardBox').classList.toggle('hide', !needsIp);

  document.getElementById('cDedup').checked = !!s.dedup_enabled;
  document.getElementById('nCool').value = String(s.cooldown_minutes || 60);
  document.getElementById('cSpool').checked = !!s.spooler_guard;
  document.getElementById('nSpool').value = String(s.spooler_max_age_minutes || 10);
  document.getElementById('cToast').checked = !!s.toasts;
  document.getElementById('cAuto').checked = !!s.auto_start;
  document.getElementById('cDump').checked = !!s.dump_jobs;

  updateTaskUi();
  updateLocksBadge();
  renderRoutes();
  renderRecent();
}

function updateTaskUi(){
  if(!state) return;
  const inst = !!state.task_installed;
  document.getElementById('btnTask').textContent = inst ? T('taskRem') : T('taskInst');
  const tb = document.getElementById('taskBadge');
  tb.textContent = inst ? T('taskOn') : T('taskOff');
  tb.className = 'badge ' + (inst ? 'bg-ok' : 'bg-muted');
}

function ipAlertState(idx, r){
  if(r.target_mode === 'Windows') return '';
  const cur = (r.printer_ip || '').trim();
  if(!cur) return 'required';
  const orig = (savedRoutes[idx]?.printer_ip || '').trim();
  if(cur !== orig) return 'unsaved';
  return '';
}

function buildDriverOptions(selected){
  let html = `<option value="">--</option>`;
  if(osDrivers.length){
    html += `<optgroup label="${esc(T('grpOsDrv'))}">`;
    osDrivers.forEach(d=>{
      const val = 'driver:' + d;
      html += `<option value="${esc(val)}" ${selected===val?'selected':''}>${esc(d)}</option>`;
    });
    html += `</optgroup>`;
  }
  if(vaultDrivers.length){
    html += `<optgroup label="${esc(T('grpVault'))}">`;
    vaultDrivers.forEach(d=>{
      const val = 'vault:' + d.filename;
      html += `<option value="${esc(val)}" ${selected===val?'selected':''}>${esc(d.filename)} (${d.size_kb} KB)</option>`;
    });
    html += `</optgroup>`;
  }
  if(printers.length){
    html += `<optgroup label="${esc(T('grpPrinters'))}">`;
    printers.forEach(p=>{
      html += `<option value="${esc(p)}" ${selected===p?'selected':''}>${esc(p)}</option>`;
    });
    html += `</optgroup>`;
  }
  if(selected && !html.includes(`value="${esc(selected)}"`)){
    html += `<option value="${esc(selected)}" selected>${esc(selected)}</option>`;
  }
  return html;
}

function renderRoutes(){
  const box = document.getElementById('routesList');
  box.innerHTML = '';
  const rports = new Set(state?.running_ports || []);
  const snmpMap = state?.route_snmp || {};

  routes.forEach((r, idx)=>{
    const ipState = ipAlertState(idx, r);
    const isWin = r.target_mode === 'Windows';
    const running = rports.has(Number(r.listen_port));
    const snmpObj = snmpMap[r.id] || null;
    const snmpTxt = snmpObj ? (lang === 'en' ? (snmpObj.status_en || snmpObj.status || '') : (snmpObj.status_ar || snmpObj.status || '')) : '';
    const snmpWarn = !!(snmpObj && snmpObj.warn);
    const pillHtml = ipState === 'required'
      ? `<span class="pill-err">${esc(T('reqPill'))}</span>`
      : ipState === 'unsaved'
      ? `<span class="pill-err">${esc(T('unsavedPill'))}</span>`
      : '';

    const div = document.createElement('div');
    div.className = 'rcard' + (ipState ? ' has-ip-alert' : '');
    div.innerHTML = `
      <div class="rhead">
        <div class="rhead-group">
          <label class="check-lbl"><input type="checkbox" ${r.enabled?'checked':''} onchange="updRoute(${idx},'enabled',this.checked)"> ${esc(T('enabled'))}</label>
          <span class="badge ${running?'bg-ok':'bg-muted'}">${running?esc(T('running')):esc(T('stopped'))}</span>
          ${snmpTxt ? `<span class="badge ${snmpWarn?'bg-warn':'bg-pri'}">${esc(snmpTxt)}</span>` : ''}
        </div>
        <div class="rhead-group">
          <button class="sm" onclick="installGate(${idx},this)">${esc(T('instPrn'))}</button>
          <button class="sm" onclick="testTarget(${idx},this)">${esc(T('testTarget'))}</button>
          ${!isWin ? `<button class="sm" onclick="testAllPorts(${idx},this)">${esc(T('testAll'))}</button>` : ''}
          ${routes.length > 1 ? `<button class="sm danger" onclick="removeRoute(${idx})">${esc(T('remove'))}</button>` : ''}
        </div>
      </div>

      <div class="grid-4">
        <div class="field">
          <label>${esc(T('gateName'))}</label>
          <input value="${esc(r.gate_queue_name)}" oninput="updRoute(${idx},'gate_queue_name',this.value)">
        </div>
        <div class="field">
          <label>${esc(T('localPort'))}</label>
          <input type="text" inputmode="numeric" lang="en" dir="ltr" class="num-ltr" value="${r.listen_port}" oninput="this.value=normDigits(this.value);updRoute(${idx},'listen_port',parseIntClean(this.value,9100))">
        </div>
        <div class="field">
          <label>${esc(T('coolGate'))}</label>
          <input type="text" inputmode="numeric" lang="en" dir="ltr" class="num-ltr" value="${r.cooldown_minutes||0}" oninput="this.value=normDigits(this.value);updRoute(${idx},'cooldown_minutes',parseIntClean(this.value,0))">
        </div>
        <div class="field">
          <label>${esc(T('mode'))}</label>
          <select onchange="updRoute(${idx},'target_mode',this.value,true)">
            <option value="Ip" ${!isWin?'selected':''}>${esc(T('modeIp'))}</option>
            <option value="Windows" ${isWin?'selected':''}>${esc(T('modeWin'))}</option>
          </select>
        </div>
      </div>

      ${!isWin ? `
      <div class="grid-ip">
        <div class="field">
          <label id="ipLbl-${idx}">${esc(T('printerIp'))} ${pillHtml}</label>
          <input id="ipInp-${idx}" type="text" lang="en" dir="ltr" class="num-ltr ${ipState?'ip-alert':''}" placeholder="192.168.1.50" value="${esc(r.printer_ip||'')}" oninput="this.value=normDigits(this.value);onIpInput(${idx},this.value)">
        </div>
        <div class="field">
          <label>${esc(T('proto'))}</label>
          <select onchange="updRoute(${idx},'protocol',this.value,true)">
            <option value="Raw" ${r.protocol==='Raw'?'selected':''}>RAW (9100)</option>
            <option value="Lpr" ${r.protocol==='Lpr'?'selected':''}>LPR (515)</option>
            <option value="Ipp" ${r.protocol==='Ipp'?'selected':''}>IPP (631)</option>
          </select>
        </div>
        <div class="field">
          <label>${esc(T('port'))}</label>
          <input type="text" inputmode="numeric" lang="en" dir="ltr" class="num-ltr" value="${r.protocol==='Lpr'?r.lpr_port:(r.protocol==='Ipp'?r.ipp_port:r.printer_port)}" oninput="this.value=normDigits(this.value);updProtoPort(${idx},parseIntClean(this.value,9100))">
        </div>
        <div class="field">
          <label>${esc(T('snmp'))}</label>
          <input type="text" lang="en" dir="ltr" class="num-ltr" value="${esc(r.snmp_community||'public')}" oninput="updRoute(${idx},'snmp_community',this.value)">
        </div>
      </div>
      ` : `
      <div class="row">
        <div class="field" style="flex:1">
          <label>${esc(T('winPrn'))}</label>
          <select onchange="updRoute(${idx},'windows_printer_name',this.value)">
            <option value="">--</option>
            ${printers.map(p=>`<option value="${esc(p)}" ${r.windows_printer_name===p?'selected':''}>${esc(p)}</option>`).join('')}
          </select>
        </div>
      </div>
      `}

      <div class="grid-drv">
        <div class="field">
          <label>${esc(T('drvSrc'))}</label>
          <select onchange="updRoute(${idx},'driver_source_printer',this.value)">${buildDriverOptions(r.driver_source_printer||'')}</select>
        </div>
        <div class="field">
          <label>${esc(T('printType'))}</label>
          <select onchange="updRoute(${idx},'is_color',this.value==='color')">
            <option value="bw" ${!r.is_color?'selected':''}>${esc(T('typeBw'))}</option>
            <option value="color" ${r.is_color?'selected':''}>${esc(T('typeColor'))}</option>
          </select>
        </div>
        ${!isWin ? `<label class="check-lbl" style="padding-bottom:8px"><input type="checkbox" ${r.fallback_enabled?'checked':''} onchange="updRoute(${idx},'fallback_enabled',this.checked)"> ${esc(T('fallback'))}</label>` : '<div></div>'}
      </div>
    `;
    box.appendChild(div);
  });
}

function onIpInput(idx, val){
  routes[idx].printer_ip = val;
  markDirty();
  const st = ipAlertState(idx, routes[idx]);
  const inp = document.getElementById('ipInp-'+idx);
  const lbl = document.getElementById('ipLbl-'+idx);
  if(inp){
    inp.classList.toggle('ip-alert', !!st);
    const card = inp.closest('.rcard');
    if(card) card.classList.toggle('has-ip-alert', !!st);
  }
  if(lbl){
    const pill = st === 'required' ? `<span class="pill-err">${esc(T('reqPill'))}</span>`
      : st === 'unsaved' ? `<span class="pill-err">${esc(T('unsavedPill'))}</span>` : '';
    lbl.innerHTML = `${esc(T('printerIp'))} ${pill}`;
  }
}

function updRoute(idx, key, val, rerender=false){
  routes[idx][key] = val;
  markDirty();
  if(rerender) renderRoutes();
}
function updProtoPort(idx, val){
  const p = routes[idx].protocol;
  if(p==='Lpr') routes[idx].lpr_port = val;
  else if(p==='Ipp') routes[idx].ipp_port = val;
  else routes[idx].printer_port = val;
  markDirty();
}

function applyCooldownToAll(){
  const val = Math.max(1, Math.min(1440, parseIntClean(document.getElementById('nCool').value, 60)));
  routes.forEach(r => { r.cooldown_minutes = val; });
  markDirty();
  renderRoutes();
  toast(T('appliedAll'), 'info');
}

function addRoute(){
  const usedPorts = new Set(routes.map(r=>Number(r.listen_port)));
  let p = 9100; while(usedPorts.has(p)) p++;
  const n = routes.length + 1;
  routes.push({
    id: 'route_' + Date.now(), enabled: true, gate_queue_name: 'DedupPrint_' + n, listen_port: p,
    driver_source_printer: '', target_mode: 'Ip', printer_ip: '', printer_port: 9100,
    protocol: 'Raw', lpr_port: 515, lpr_queue: 'lp', ipp_port: 631, ipp_path: '/ipp/print',
    fallback_enabled: false, windows_printer_name: '', snmp_community: 'public', cooldown_minutes: 0, is_color: false
  });
  markDirty();
  renderRoutes();
}
function removeRoute(idx){ routes.splice(idx, 1); markDirty(); renderRoutes(); }

async function saveSettings(){
  if(!state) return;
  const payload = Object.assign({}, state.settings, {
    routes,
    dedup_enabled: document.getElementById('cDedup').checked,
    cooldown_minutes: Math.max(1, Math.min(1440, parseIntClean(document.getElementById('nCool').value, 60))),
    spooler_guard: document.getElementById('cSpool').checked,
    spooler_max_age_minutes: Math.max(1, Math.min(120, parseIntClean(document.getElementById('nSpool').value, 10))),
    toasts: document.getElementById('cToast').checked,
    auto_start: document.getElementById('cAuto').checked,
    dump_jobs: document.getElementById('cDump').checked,
    lang
  });
  const r = await api('/api/settings', payload);
  toast(r.data.message || r.data.error || 'Error', r.ok ? 'ok' : 'err');
  if(r.ok) await loadState();
}

async function installGate(idx, btn){
  const g = routes[idx];
  const done = setBtnLoading(btn, T('working'));
  const r = await api('/api/install', {
    route_id: g.id, gate_queue_name: g.gate_queue_name, listen_port: Number(g.listen_port),
    source_printer: g.driver_source_printer || ''
  });
  done();
  toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
}

async function testTarget(idx, btn){
  const done = setBtnLoading(btn, T('working'));
  const r = await api('/api/test-target', routes[idx]);
  done();
  toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
}

async function testAllPorts(idx, btn){
  const g = routes[idx];
  const done = setBtnLoading(btn, T('working'));
  const r = await api('/api/test-all', { ip: g.printer_ip || '', snmp_community: g.snmp_community || 'public' });
  done();
  toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
}

async function clearLocks(){
  const r = await api('/api/clear-locks', {});
  if(r.ok) await loadState();
  toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
}

async function unlockOne(sha_key){
  const r = await api('/api/unlock-one', { sha_key });
  if(r.ok) await loadState();
  toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
}

async function toggleTask(btn){
  const done = setBtnLoading(btn, T('working'));
  const url = state?.task_installed ? '/api/task/remove' : '/api/task/install';
  const r = await api(url, {});
  if(r.ok) await loadState();
  done();
  toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
}

function renderRecent(){
  const tb = document.getElementById('recentBody');
  tb.innerHTML = '';
  const list = state?.recent || [];
  if(!list.length){
    tb.innerHTML = `<tr><td colspan="4" style="text-align:center;color:var(--muted)">${esc(T('noRecent'))}</td></tr>`;
    return;
  }
  list.forEach(j=>{
    const tr = document.createElement('tr');
    const unlockBtn = j.is_locked ? `<button class="sm warn-btn" onclick="unlockOne('${esc(j.sha_key)}')">${esc(T('unlockOne'))}</button>` : '';
    tr.innerHTML = `<td class="mono"><bdi dir="ltr">${esc(j.time)}</bdi></td><td><bdi dir="ltr">${esc(j.label||'-')}</bdi></td><td class="num-ltr">${esc(j.size_kb||'')}</td><td><div style="display:flex;gap:6px;flex-wrap:wrap">${unlockBtn}<button class="sm" onclick="reprint('${esc(j.sha_key)}')">${esc(T('reprint'))}</button></div></td>`;
    tb.appendChild(tr);
  });
}

async function reprint(sha_key){
  const r = await api('/api/reprint', { sha_key });
  if(r.ok) await loadState();
  toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
}

/* TAB 2: DRIVERS & ANTI-BYPASS */
async function loadDriversTab(force=false){
  const q = force ? '?refresh=1' : '';
  const [dr, dp] = await Promise.all([api('/api/drivers'+q), api('/api/direct-printers'+q)]);
  if(dr.ok){ vaultDrivers = dr.data.vault || []; osDrivers = dr.data.os_drivers || []; }
  if(dp.ok){ directPrinters = dp.data.printers || []; }
  renderDriversUi();
}

function renderDriversUi(){
  const dpb = document.getElementById('directPrintersBody');
  dpb.innerHTML = '';
  if(!directPrinters.length){
    dpb.innerHTML = `<tr><td colspan="5" style="text-align:center;color:var(--muted)">${esc(T('noDirect'))}</td></tr>`;
  } else {
    directPrinters.forEach(p=>{
      const tr = document.createElement('tr');
      tr.innerHTML = `
        <td><b><bdi dir="ltr">${esc(p.name)}</bdi></b></td>
        <td><bdi dir="ltr">${esc(p.driver_name||'-')}</bdi></td>
        <td class="mono"><bdi dir="ltr">${esc(p.port_name||'-')}</bdi></td>
        <td><span class="badge ${p.hidden?'bg-ok':'bg-warn'}">${esc(p.hidden?T('hid'):T('vis'))}</span></td>
        <td>${p.hidden
          ? `<button class="sm ok-btn" onclick="restoreDirect('${esc(p.name)}',this)">${esc(T('restBtn'))}</button>`
          : `<button class="sm danger" onclick="hideDirect('${esc(p.name)}',this)">${esc(T('hideBtn'))}</button>`
        }</td>`;
      dpb.appendChild(tr);
    });
  }

  const vb = document.getElementById('vaultBody');
  vb.innerHTML = '';
  if(!vaultDrivers.length){
    vb.innerHTML = `<tr><td colspan="4" style="text-align:center;color:var(--muted)">${esc(T('noVault'))}</td></tr>`;
  } else {
    vaultDrivers.forEach(v=>{
      const tr = document.createElement('tr');
      tr.innerHTML = `
        <td class="mono"><b><bdi dir="ltr">${esc(v.filename)}</bdi></b></td>
        <td><span class="badge bg-pri">${esc(v.kind.toUpperCase())}</span></td>
        <td class="num-ltr">${v.size_kb} KB</td>
        <td><button class="sm danger" onclick="delVaultDriver('${esc(v.filename)}')">${esc(T('del'))}</button></td>`;
      vb.appendChild(tr);
    });
  }
  renderOsDrivers();
}

function renderOsDrivers(){
  const q = (document.getElementById('osDrvFilter')?.value || '').trim().toLowerCase();
  const list = osDrivers.filter(d => !q || d.toLowerCase().includes(q));
  document.getElementById('osDrvCount').textContent = list.length;
  const box = document.getElementById('osDrvList');
  box.innerHTML = list.map(d=>`<span class="driver-chip"><bdi dir="ltr">${esc(d)}</bdi></span>`).join('');
}

function hideDirect(name, btn){
  askConfirm(T('hideBtn'), T('confirmHidePrn')(name), async ()=>{
    const done = setBtnLoading(btn, T('hiding'));
    const r = await api('/api/direct-printers/hide', { name });
    await loadDriversTab();
    done();
    toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
  }, true);
}

async function restoreDirect(name, btn){
  const done = setBtnLoading(btn, T('restoring'));
  const r = await api('/api/direct-printers/restore', { name });
  await loadDriversTab();
  done();
  toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
}

const dz = document.getElementById('dropZone');
dz.addEventListener('dragover', e=>{ e.preventDefault(); dz.classList.add('drag'); });
dz.addEventListener('dragleave', ()=>dz.classList.remove('drag'));
dz.addEventListener('drop', e=>{ e.preventDefault(); dz.classList.remove('drag'); if(e.dataTransfer.files[0]) uploadDriverFile(e.dataTransfer.files[0]); });

async function uploadDriverFile(file){
  if(!file) return;
  document.getElementById('drvFile').value = '';
  if(file.size > 25 * 1024 * 1024){
    toast(lang==='en'?'Max file size is 25 MB.':'الحد الأقصى لحجم الملف 25 ميجابايت.', 'err');
    return;
  }
  const reader = new FileReader();
  reader.onload = async () => {
    const res = String(reader.result || '');
    const b64 = res.includes(',') ? res.split(',')[1] : res;
    const r = await api('/api/drivers/upload', { filename: file.name, data_b64: b64 });
    if(r.ok){ await loadDriversTab(); renderRoutes(); }
    toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
  };
  reader.readAsDataURL(file);
}

function delVaultDriver(filename){
  askConfirm(T('del'), T('confirmDelFile')(filename), async ()=>{
    const r = await api('/api/drivers/delete', { filename });
    if(r.ok){ await loadDriversTab(); renderRoutes(); }
    toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
  }, true);
}

/* TAB 3: ANALYTICS & SAVINGS */
function gateIsColor(gateId, gateName){
  const list = analyticsData?.routes || routes || [];
  const found = list.find(r => r.id === gateId || r.gate_queue_name === gateName);
  return !!(found && found.is_color);
}
function gateUnitCost(gateId, gateName){
  const bw = Number(analyticsData?.cost_per_sheet ?? 1.0);
  const clr = Number(analyticsData?.cost_per_sheet_color ?? 5.0);
  return gateIsColor(gateId, gateName) ? clr : bw;
}

function populateAnalyticsDropdowns(){
  if(!analyticsData) return;
  const months = Array.from(new Set((analyticsData.monthly_stats || []).map(x=>x.month))).sort().reverse();
  const selM = document.getElementById('selMonth');
  const prevM = selM.value;
  selM.innerHTML = `<option value="">${esc(T('allMonths'))}</option>` + months.map(m=>`<option value="${esc(m)}">${esc(m)}</option>`).join('');
  if(prevM && months.includes(prevM)) selM.value = prevM;

  const gSet = new Map();
  (analyticsData.routes || []).forEach(r => gSet.set(r.gate_queue_name, r.gate_queue_name));
  (analyticsData.monthly_stats || []).forEach(x => { const nm = x.gate_name || x.gate_id; if(nm) gSet.set(nm, nm); });
  const selG = document.getElementById('selGate');
  const prevG = selG.value;
  selG.innerHTML = `<option value="">${esc(T('allGates'))}</option>` + Array.from(gSet.keys()).sort().map(g=>`<option value="${esc(g)}">${esc(g)}</option>`).join('');
  if(prevG && gSet.has(prevG)) selG.value = prevG;
}

async function loadAnalytics(){
  const r = await api('/api/analytics');
  if(!r.ok) return;
  analyticsData = r.data;
  document.getElementById('inCostBw').value = String(analyticsData.cost_per_sheet ?? 1.0);
  document.getElementById('inCostClr').value = String(analyticsData.cost_per_sheet_color ?? 5.0);
  document.getElementById('inCurrency').value = analyticsData.currency || 'ج.م';
  populateAnalyticsDropdowns();
  renderAnalytics();
}

async function saveAnalyticsPrefs(){
  const cost_per_sheet = Math.max(0, parseFloatClean(document.getElementById('inCostBw').value, 1.0));
  const cost_per_sheet_color = Math.max(0, parseFloatClean(document.getElementById('inCostClr').value, 5.0));
  const currency = (document.getElementById('inCurrency').value || 'ج.م').trim().slice(0, 12) || 'ج.م';
  const r = await api('/api/analytics/prefs', { cost_per_sheet, cost_per_sheet_color, currency });
  if(r.ok) await loadAnalytics();
  toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
}

function openExportModal(){
  if(!analyticsData) return;
  const today = analyticsData.current_date || new Date().toISOString().slice(0,10);
  const dates = Array.from(new Set((analyticsData.daily_stats || []).map(x=>x.date))).sort();
  const defFrom = dates.length ? dates[0] : (today.slice(0,8) + '01');
  const defTo = dates.length ? dates[dates.length - 1] : today;
  document.getElementById('emFrom').value = defFrom;
  document.getElementById('emTo').value = defTo;
  document.getElementById('emName').value = analyticsData.last_export_name || 'DedupPrint_Analytics';
  document.getElementById('exportModal').classList.add('show');
}
function closeExportModal(){ document.getElementById('exportModal').classList.remove('show'); }
async function runAnalyticsExport(){
  const from = encodeURIComponent(document.getElementById('emFrom').value || '');
  const to = encodeURIComponent(document.getElementById('emTo').value || '');
  const rawName = (document.getElementById('emName').value || 'DedupPrint_Analytics').trim().replace(/\.(xlsx|csv)$/i,'') || 'DedupPrint_Analytics';
  closeExportModal();
  if(analyticsData) analyticsData.last_export_name = rawName;
  await downloadFile(`/api/analytics/xlsx?from=${from}&to=${to}&name=${encodeURIComponent(rawName)}`, `${rawName}.xlsx`);
}

function renderAnalytics(){
  if(!analyticsData) return;
  const selM = document.getElementById('selMonth').value || '';
  const selG = document.getElementById('selGate').value || '';
  const curr = analyticsData.currency || 'ج.م';

  const scopedAllMonths = (analyticsData.monthly_stats || []).filter(x => !selG || (x.gate_name || x.gate_id) === selG);
  const rows = scopedAllMonths.filter(x => !selM || x.month === selM);

  let totPr = 0, totBl = 0, totSpent = 0, totSaved = 0;
  rows.forEach(x=>{
    const unit = gateUnitCost(x.gate_id, x.gate_name);
    totPr += x.printed || 0;
    totBl += x.blocked || 0;
    totSpent += (x.printed || 0) * unit;
    totSaved += (x.blocked || 0) * unit;
  });

  document.getElementById('akValPrinted').textContent = totPr;
  document.getElementById('akValBlocked').textContent = totBl;
  document.getElementById('akValSpent').textContent = `${totSpent.toFixed(2)} ${curr}`;
  document.getElementById('akValMoney').textContent = `${totSaved.toFixed(2)} ${curr}`;
  document.getElementById('chartScopeBadge').textContent = selG || T('allGates');

  // Monthly SVG Dual-Series Chart (smart deduplicated integer ticks)
  const byMonth = {};
  scopedAllMonths.forEach(x=>{
    if(!byMonth[x.month]) byMonth[x.month] = { printed:0, blocked:0 };
    byMonth[x.month].printed += x.printed || 0;
    byMonth[x.month].blocked += x.blocked || 0;
  });
  const mKeys = Object.keys(byMonth).sort().slice(-8);
  const cbox = document.getElementById('chartBox');
  if(!mKeys.length){
    cbox.innerHTML = `<div style="text-align:center;color:var(--muted);padding:28px">${esc(T('noAn'))}</div>`;
  } else {
    const W = Math.max(520, mKeys.length * 92 + 60), H = 220, padL = 44, padB = 34, padT = 20;
    const plotH = H - padT - padB;
    const maxV = Math.max(1, ...mKeys.map(k => Math.max(byMonth[k].printed, byMonth[k].blocked)));
    const tickCount = Math.min(4, maxV);
    const ticks = [];
    for(let i=0;i<=tickCount;i++){
      const v = Math.round((maxV * i) / tickCount);
      if(!ticks.includes(v)) ticks.push(v);
    }
    let svg = `<svg viewBox="0 0 ${W} ${H}" style="width:100%;max-height:240px;display:block" dir="ltr">`;
    ticks.forEach(val=>{
      const y = padT + plotH - (val / maxV) * plotH;
      svg += `<line x1="${padL}" y1="${y}" x2="${W-12}" y2="${y}" stroke="#e2e8f0" stroke-width="1"/>`;
      svg += `<text x="${padL-8}" y="${y+4}" text-anchor="end" font-size="11" fill="#64748b">${val}</text>`;
    });
    const step = (W - padL - 20) / mKeys.length;
    mKeys.forEach((k, i)=>{
      const cx = padL + step * i + step / 2;
      const bw = Math.min(26, step * 0.30);
      const hp = (byMonth[k].printed / maxV) * plotH;
      const hb = (byMonth[k].blocked / maxV) * plotH;
      svg += `<rect x="${cx - bw - 3}" y="${padT + plotH - hp}" width="${bw}" height="${hp}" rx="4" fill="#2563eb"/>`;
      svg += `<rect x="${cx + 3}" y="${padT + plotH - hb}" width="${bw}" height="${hb}" rx="4" fill="#10b981"/>`;
      svg += `<text x="${cx}" y="${H - 12}" text-anchor="middle" font-size="11" font-weight="700" fill="#334155">${esc(k)}</text>`;
    });
    svg += `</svg>`;
    cbox.innerHTML = svg;
  }

  // Per-Gate Table (Row 1 = Grand Total, Rows below = Per Printer)
  const byGate = {};
  rows.forEach(x=>{
    const name = x.gate_name || x.gate_id || 'DedupPrint';
    if(!byGate[name]) byGate[name] = { gate_id: x.gate_id, printed:0, blocked:0 };
    byGate[name].printed += x.printed || 0;
    byGate[name].blocked += x.blocked || 0;
  });
  const tb = document.getElementById('anTableBody');
  tb.innerHTML = '';
  const gNames = Object.keys(byGate).sort();
  if(!gNames.length){
    tb.innerHTML = `<tr><td colspan="6" style="text-align:center;color:var(--muted)">${esc(T('noAn'))}</td></tr>`;
  } else {
    const sumTr = document.createElement('tr');
    sumTr.style.background = '#eff6ff';
    sumTr.innerHTML = `<td><b>${esc(T('total'))}</b></td><td>—</td><td class="num-ltr"><b>${totPr}</b></td><td class="num-ltr" style="color:var(--ok)"><b>${totBl}</b></td><td><b>${totSpent.toFixed(2)} ${esc(curr)}</b></td><td style="color:var(--pri)"><b>${totSaved.toFixed(2)} ${esc(curr)}</b></td>`;
    tb.appendChild(sumTr);
    gNames.forEach(g=>{
      const info = byGate[g];
      const clr = gateIsColor(info.gate_id, g);
      const unit = gateUnitCost(info.gate_id, g);
      const sp = (info.printed * unit).toFixed(2);
      const sv = (info.blocked * unit).toFixed(2);
      const tr = document.createElement('tr');
      tr.innerHTML = `<td><b><bdi dir="ltr">${esc(g)}</bdi></b></td><td><span class="badge ${clr?'bg-pri':'bg-muted'}">${esc(clr?T('typeColor'):T('typeBw'))}</span></td><td class="num-ltr">${info.printed}</td><td class="num-ltr" style="color:var(--ok);font-weight:700">${info.blocked}</td><td>${sp} ${esc(curr)}</td><td><b>${sv} ${esc(curr)}</b></td>`;
      tb.appendChild(tr);
    });
  }
}

/* TAB 4: EVENT LOGS */
function setLogSrc(s){
  logSrc = s;
  document.querySelectorAll('#srcPills .pill-btn').forEach(b=>{
    b.classList.toggle('active', (b.dataset.src||'') === s);
  });
  loadLogs();
}
function debLogs(){ clearTimeout(debT); debT = setTimeout(loadLogs, 220); }
function downloadLogs(isExcel){
  const s = encodeURIComponent(logSrc), q = encodeURIComponent(document.getElementById('fQ').value || '');
  downloadFile(`/api/export?xlsx=${isExcel?1:0}&src=${s}&q=${q}`, isExcel ? 'DedupPrint_Logs.xlsx' : 'DedupPrint_Logs.txt');
}
function formatLogMsgHtml(raw){
  const cleaned = cleanMsg(raw);
  // Isolate technical tokens (IP:port, [Gate], hash=..., KB) in <bdi dir="ltr"> so RTL Arabic stays clean
  return esc(cleaned).replace(/(\[[A-Za-z0-9_.\- ]+\]|\b\d{1,3}(?:\.\d{1,3}){3}(?::\d+)?\b|\b(?:RAW|LPR|IPP|SNMP)\b|\bhash=[A-Fa-f0-9]+\b|\bID=[^\s|]+|\b\d+(?:\.\d+)?\s?KB\b)/g, '<bdi dir="ltr">$1</bdi>');
}
async function loadLogs(){
  const s = encodeURIComponent(logSrc), q = encodeURIComponent(document.getElementById('fQ').value || '');
  const r = await api(`/api/logs?src=${s}&q=${q}`);
  if(!r.ok) return;
  const tb = document.getElementById('logBody');
  tb.innerHTML = '';
  (r.data.items || []).forEach(e=>{
    const tr = document.createElement('tr');
    tr.className = 'clickable';
    let stBadge = `<span class="badge bg-muted">${esc(T('stInfo'))}</span>`;
    if(e.message.startsWith('مرفوض') || e.message.startsWith('Blocked')){
      tr.classList.add('log-dup');
      stBadge = `<span class="badge bg-warn">${esc(T('stDup'))}</span>`;
    } else if(/فشل|انقطاع|Paper Jam|تلاعب|تنبيه أمني|failed|Offline|tampering/i.test(e.message)){
      tr.classList.add('log-err');
      stBadge = `<span class="badge bg-err">${esc(T('stErr'))}</span>`;
    } else if(/تم الإرسال|تمت الطباعة|Forwarded|was printed|Printed/i.test(e.message)){
      tr.classList.add('log-ok');
      stBadge = `<span class="badge bg-ok">${esc(T('stOk'))}</span>`;
    } else if(/بنجاح|successfully/i.test(e.message)){
      tr.classList.add('log-ok');
      stBadge = `<span class="badge bg-pri">${esc(T('stSucc'))}</span>`;
    }
    tr.innerHTML = `<td class="mono" style="white-space:nowrap"><bdi dir="ltr">${esc(e.time)}</bdi></td><td><span class="badge bg-pri">${esc(e.source)}</span></td><td>${stBadge}</td><td>${formatLogMsgHtml(e.message)}</td>`;
    tr.onclick = ()=>{ navigator.clipboard?.writeText(`${e.time}\t[${e.source}]\t${cleanMsg(e.message)}`); toast(T('copied'),'info'); };
    tb.appendChild(tr);
  });
}

/* CONFIG & ACCOUNT */
function exportConfig(){ downloadFile('/api/config/export', 'DedupPrint_Config.json'); }
async function importConfig(inp){
  const f = inp.files?.[0]; inp.value = ''; if(!f) return;
  try {
    const obj = JSON.parse(await f.text());
    const r = await api('/api/config/import', obj);
    if(r.ok) await loadState();
    toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
  } catch { toast(lang==='en'?'Invalid JSON file.':'ملف JSON غير صالح.', 'err'); }
}
function factoryReset(){
  askConfirm(T('reset'), T('confirmReset'), async ()=>{
    const r = await api('/api/factory-reset', {});
    if(r.ok){ toast(r.data.message, 'info'); setTimeout(()=>location.reload(), 900); }
    else toast(r.data.error, 'err');
  }, true);
}
function openPwdModal(){
  ['pmCur','pmNew','pmNew2'].forEach(id=>document.getElementById(id).value='');
  document.getElementById('pwdModal').classList.add('show');
}
function closePwdModal(){ document.getElementById('pwdModal').classList.remove('show'); }
async function submitChangePwd(){
  const r = await api('/api/auth/change', {
    current: document.getElementById('pmCur').value,
    new_password: document.getElementById('pmNew').value,
    confirm: document.getElementById('pmNew2').value
  });
  toast(r.data.message || r.data.error, r.ok ? 'ok' : 'err');
  if(r.ok) closePwdModal();
}
function exitApp(){
  askConfirm(T('exit'), T('confirmExit'), async ()=>{ await api('/api/exit', {}); window.close(); }, true);
}

['cDedup','nCool','cSpool','nSpool','cToast','cAuto','cDump'].forEach(id=>{
  const el = document.getElementById(id);
  if(el){
    el.addEventListener('change', markDirty);
    if(el.type==='text'){
      el.addEventListener('input', ()=>{ el.value = normDigits(el.value); markDirty(); });
    }
  }
});
['inCostBw','inCostClr'].forEach(id=>{
  const el = document.getElementById(id);
  if(el) el.addEventListener('input', ()=>{ el.value = normDigits(el.value); });
});
boot();
</script>
</body></html>"##;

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
#[derive(Deserialize)]
struct DriverUploadReq { filename: String, data_b64: String }
#[derive(Deserialize)]
struct DriverDeleteReq { filename: String }
#[derive(Deserialize)]
struct PrinterNameReq { name: String }
#[derive(Deserialize)]
struct AnalyticsPrefsReq {
    cost_per_sheet: f64,
    #[serde(default)] cost_per_sheet_color: Option<f64>,
    currency: String,
}

pub fn start(gate: Arc<GateServer>, snmp: Arc<SnmpMonitor>, on_exit: Arc<dyn Fn() + Send + Sync>) -> u16 {
    let server = Server::http("127.0.0.1:0").expect("bind local web ui");
    let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(0);
    let sessions: Arc<Mutex<HashMap<String, String>>> = Arc::new(Mutex::new(HashMap::new()));

    // Pre-warm OS driver/printer/task caches in background so UI tabs open instantly (<10ms)
    std::thread::spawn(|| {
        crate::drivers::warm_caches();
        let _ = crate::spooler::is_scheduled_task_installed();
    });

    std::thread::spawn(move || {
        for req in server.incoming_requests() {
            let g = Arc::clone(&gate);
            let sn = Arc::clone(&snmp);
            let sess = Arc::clone(&sessions);
            let ex = Arc::clone(&on_exit);
            std::thread::spawn(move || {
                handle_req(req, port, &g, &sn, &sess, &ex);
            });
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

fn read_body_limited(req: &mut Request, max_bytes: u64) -> Result<String, String> {
    let mut buf = Vec::new();
    let mut reader = req.as_reader().take(max_bytes + 1);
    let _ = reader.read_to_end(&mut buf);
    if buf.len() as u64 > max_bytes {
        return Err("Request body too large.".into());
    }
    Ok(String::from_utf8_lossy(&buf).to_string())
}

fn read_body(req: &mut Request) -> String {
    read_body_limited(req, 512 * 1024).unwrap_or_default()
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

fn sanitize_export_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .take(64)
        .collect();
    let trimmed = cleaned.trim_matches('.').trim();
    if trimmed.is_empty() { "DedupPrint_Analytics".to_string() } else { trimmed.to_string() }
}

fn validate_single_route(r: &mut PrinterRoute, all_gate_names_lower: &HashSet<String>) -> Result<(), String> {
    r.gate_queue_name = r.gate_queue_name.trim().to_string();
    r.driver_source_printer = r.driver_source_printer.trim().to_string();
    r.cooldown_minutes = r.cooldown_minutes.min(1440);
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

fn preserve_server_fields(next: &mut AppSettings, cur: &AppSettings) {
    next.pwd_hash = cur.pwd_hash.clone();
    next.pwd_salt = cur.pwd_salt.clone();
    next.pwd_iter = cur.pwd_iter;
    next.snmp_interval_sec = cur.snmp_interval_sec;
    next.total_printed = cur.total_printed;
    next.total_blocked = cur.total_blocked;
    next.hidden_printers = cur.hidden_printers.clone();
    next.monthly_stats = cur.monthly_stats.clone();
    next.daily_stats = cur.daily_stats.clone();
    next.cost_per_sheet = cur.cost_per_sheet;
    next.cost_per_sheet_color = cur.cost_per_sheet_color;
    next.currency = cur.currency.clone();
    next.last_export_name = cur.last_export_name.clone();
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
                ("b-err", if en { "No active print gates (check local ports)".into() } else { "لا توجد بوابة طباعة نشطة حالياً (تحقق من المنافذ المحلية)".into() })
            } else if unconfigured {
                ("b-warn", if en { format!("{}/{} gate(s) running — enter target printer IP and click Save", rports.len(), enabled_count) } else { format!("تعمل {}/{} بوابات — يرجى إدخال عنوان IP الطابعة وحفظ الإعدادات", rports.len(), enabled_count) })
            } else if !s.dedup_enabled {
                ("b-warn", if en { format!("{}/{} gate(s) running — Warning: Deduplication is OFF", rports.len(), enabled_count) } else { format!("تعمل {}/{} بوابات — تنبيه: منع التكرار متوقف حالياً", rports.len(), enabled_count) })
            } else if snmp.has_warning() {
                ("b-warn", if en { format!("{}/{} gate(s) running (Dedup ON) — Printer alert active", rports.len(), enabled_count) } else { format!("تعمل {}/{} بوابات ومنع التكرار مفعّل — يوجد تنبيه من إحدى الطابعات", rports.len(), enabled_count) })
            } else {
                ("b-ok", if en { format!("{}/{} gate(s) active | Deduplication ON ({} min)", rports.len(), enabled_count, s.cooldown_minutes) } else { format!("تعمل {}/{} بوابات بنجاح | منع التكرار مفعّل ({} دقيقة)", rports.len(), enabled_count, s.cooldown_minutes) })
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
            let list: Vec<String> = crate::raw_printer::installed()
                .into_iter()
                .filter(|p| !crate::drivers::is_virtual_junk_driver(p))
                .collect();
            let _ = req.respond(json_resp(200, serde_json::json!({"printers": list}), None));
        }
        (Method::Get, "/api/drivers") => {
            let force = parse_query(&url, "refresh") == "1";
            let _ = req.respond(json_resp(200, serde_json::json!({
                "vault": crate::drivers::list_vault_drivers(),
                "os_drivers": crate::drivers::list_installed_os_drivers_fresh(force)
            }), None));
        }
        (Method::Post, "/api/drivers/upload") => {
            let Ok(body) = read_body_limited(&mut req, 36 * 1024 * 1024) else {
                let _ = req.respond(json_resp(413, serde_json::json!({"error":"File exceeds 25 MB limit."}), None));
                return;
            };
            let Ok(up) = serde_json::from_str::<DriverUploadReq>(&body) else {
                let _ = req.respond(json_resp(400, serde_json::json!({"error":"Invalid upload payload."}), None));
                return;
            };
            let Ok(bytes) = B64.decode(up.data_b64.trim()) else {
                let _ = req.respond(json_resp(400, serde_json::json!({"error":"Invalid base64 payload."}), None));
                return;
            };
            match crate::drivers::save_vault_driver(&up.filename, &bytes) {
                Ok(drv) => {
                    let msg = if settings::is_en() {
                        format!("Uploaded {} ({} KB) to Driver Vault.", drv.filename, drv.size_kb)
                    } else {
                        format!("تم رفع التعريف {} ({} KB) إلى مخزن التعريفات.", drv.filename, drv.size_kb)
                    };
                    let _ = req.respond(json_resp(200, serde_json::json!({"message": msg, "driver": drv}), None));
                }
                Err(e) => { let _ = req.respond(json_resp(400, serde_json::json!({"error": e}), None)); }
            }
        }
        (Method::Post, "/api/drivers/delete") => {
            let body = read_body(&mut req);
            let Ok(dr) = serde_json::from_str::<DriverDeleteReq>(&body) else {
                let _ = req.respond(json_resp(400, serde_json::json!({"error":"Invalid request"}), None));
                return;
            };
            match crate::drivers::delete_vault_driver(&dr.filename) {
                Ok(()) => {
                    let msg = if settings::is_en() { "Driver removed from vault." } else { "تم حذف التعريف من المخزن." };
                    let _ = req.respond(json_resp(200, serde_json::json!({"message": msg}), None));
                }
                Err(e) => { let _ = req.respond(json_resp(400, serde_json::json!({"error": e}), None)); }
            }
        }
        (Method::Get, "/api/direct-printers") => {
            let force = parse_query(&url, "refresh") == "1";
            let _ = req.respond(json_resp(200, serde_json::json!({
                "printers": crate::drivers::list_direct_printers_fresh(force)
            }), None));
        }
        (Method::Post, "/api/direct-printers/hide") => {
            let body = read_body(&mut req);
            let Ok(pr) = serde_json::from_str::<PrinterNameReq>(&body) else {
                let _ = req.respond(json_resp(400, serde_json::json!({"error":"Invalid request"}), None));
                return;
            };
            let msg = crate::drivers::hide_direct_printer(&pr.name);
            let ok = msg.starts_with("OK");
            let clean = msg.trim_start_matches("OK:").trim().to_string();
            let _ = req.respond(json_resp(if ok { 200 } else { 400 }, serde_json::json!({"message": clean, "error": if ok { "" } else { &clean }}), None));
        }
        (Method::Post, "/api/direct-printers/restore") => {
            let body = read_body(&mut req);
            let Ok(pr) = serde_json::from_str::<PrinterNameReq>(&body) else {
                let _ = req.respond(json_resp(400, serde_json::json!({"error":"Invalid request"}), None));
                return;
            };
            let msg = crate::drivers::restore_direct_printer(&pr.name);
            let ok = msg.starts_with("OK");
            let clean = msg.trim_start_matches("OK:").trim().to_string();
            let _ = req.respond(json_resp(if ok { 200 } else { 400 }, serde_json::json!({"message": clean, "error": if ok { "" } else { &clean }}), None));
        }
        (Method::Get, "/api/analytics") => {
            let s = settings::get();
            let _ = req.respond(json_resp(200, serde_json::json!({
                "cost_per_sheet": s.cost_per_sheet,
                "cost_per_sheet_color": s.cost_per_sheet_color,
                "currency": s.currency,
                "last_export_name": s.last_export_name,
                "total_printed": s.total_printed,
                "total_blocked": s.total_blocked,
                "monthly_stats": s.monthly_stats,
                "daily_stats": s.daily_stats,
                "routes": s.routes,
                "current_month": crate::log::current_month(),
                "current_date": crate::log::current_date()
            }), None));
        }
        (Method::Post, "/api/analytics/prefs") => {
            let body = read_body(&mut req);
            let Ok(p) = serde_json::from_str::<AnalyticsPrefsReq>(&body) else {
                let _ = req.respond(json_resp(400, serde_json::json!({"error":"Invalid analytics preferences"}), None));
                return;
            };
            let mut s = settings::get();
            if p.cost_per_sheet.is_finite() && p.cost_per_sheet >= 0.0 {
                s.cost_per_sheet = p.cost_per_sheet.min(100000.0);
            }
            if let Some(c) = p.cost_per_sheet_color {
                if c.is_finite() && c >= 0.0 {
                    s.cost_per_sheet_color = c.min(100000.0);
                }
            }
            let curr: String = p.currency
                .trim()
                .chars()
                .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | '"' | '\'' | '\\' | '/' | ','))
                .take(12)
                .collect();
            if !curr.is_empty() { s.currency = curr; }
            settings::set_and_save(s);
            let msg = if settings::is_en() { "Cost settings saved." } else { "تم حفظ إعدادات التكلفة بنجاح." };
            let _ = req.respond(json_resp(200, serde_json::json!({"message": msg}), None));
        }
        (Method::Get, "/api/analytics/xlsx") | (Method::Get, "/api/analytics/csv") => {
            let from_d = parse_query(&url, "from");
            let to_d = parse_query(&url, "to");
            let raw_name = parse_query(&url, "name");
            let mut s = settings::get();
            let fname = if raw_name.trim().is_empty() {
                sanitize_export_name(&s.last_export_name)
            } else {
                let clean = sanitize_export_name(&raw_name);
                if clean != s.last_export_name {
                    s.last_export_name = clean.clone();
                    settings::set_and_save(s.clone());
                }
                clean
            };
            let en = s.lang == "en";
            let mut day_rows: Vec<crate::xlsx::AnalyticsDayRow> = Vec::new();

            if !s.daily_stats.is_empty() {
                for d in &s.daily_stats {
                    if !from_d.is_empty() && d.date < from_d { continue; }
                    if !to_d.is_empty() && d.date > to_d { continue; }
                    let is_color = s.routes.iter().find(|r| r.id == d.gate_id || r.gate_queue_name == d.gate_name).map(|r| r.is_color).unwrap_or(false);
                    let unit = if is_color { s.cost_per_sheet_color } else { s.cost_per_sheet };
                    day_rows.push(crate::xlsx::AnalyticsDayRow {
                        date: d.date.clone(),
                        gate_name: d.gate_name.clone(),
                        is_color,
                        printed: d.printed,
                        blocked: d.blocked,
                        unit_cost: unit,
                    });
                }
            } else {
                let from_m = if from_d.len() >= 7 { &from_d[..7] } else { from_d.as_str() };
                let to_m = if to_d.len() >= 7 { &to_d[..7] } else { to_d.as_str() };
                for m in &s.monthly_stats {
                    if !from_m.is_empty() && m.month.as_str() < from_m { continue; }
                    if !to_m.is_empty() && m.month.as_str() > to_m { continue; }
                    let is_color = s.routes.iter().find(|r| r.id == m.gate_id || r.gate_queue_name == m.gate_name).map(|r| r.is_color).unwrap_or(false);
                    let unit = if is_color { s.cost_per_sheet_color } else { s.cost_per_sheet };
                    day_rows.push(crate::xlsx::AnalyticsDayRow {
                        date: m.month.clone(),
                        gate_name: m.gate_name.clone(),
                        is_color,
                        printed: m.printed,
                        blocked: m.blocked,
                        unit_cost: unit,
                    });
                }
            }

            let period = if from_d.is_empty() && to_d.is_empty() {
                if en { "All Dates".to_string() } else { "كل الفترات".to_string() }
            } else if en {
                format!("{} to {}", from_d, to_d)
            } else {
                format!("{} إلى {}", from_d, to_d)
            };

            let bytes = crate::xlsx::build_analytics_xlsx(en, &period, &s.currency, &day_rows);
            let mut r = Response::from_data(bytes);
            let cd = format!("attachment; filename=\"{}.xlsx\"", fname);
            r.add_header(Header::from_bytes(&b"Content-Type"[..], &b"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"[..]).unwrap());
            r.add_header(Header::from_bytes(&b"Content-Disposition"[..], cd.as_bytes()).unwrap());
            add_sec_headers(&mut r);
            let _ = req.respond(r);
        }
        (Method::Get, "/api/logs") => {
            let src = parse_query(&url, "src");
            let q = parse_query(&url, "q");
            let items = crate::log::snapshot(if src.is_empty() { None } else { Some(&src) }, if q.is_empty() { None } else { Some(&q) });
            let _ = req.respond(json_resp(200, serde_json::json!({"items": items}), None));
        }
        (Method::Get, "/api/export") => {
            let is_xlsx = parse_query(&url, "xlsx") == "1" || parse_query(&url, "csv") == "1";
            let src = parse_query(&url, "src");
            let q = parse_query(&url, "q");
            let src_opt = if src.is_empty() { None } else { Some(src.as_str()) };
            let q_opt = if q.is_empty() { None } else { Some(q.as_str()) };
            if is_xlsx {
                let bytes = crate::log::export_xlsx(src_opt, q_opt);
                let mut r = Response::from_data(bytes);
                r.add_header(Header::from_bytes(&b"Content-Type"[..], &b"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"[..]).unwrap());
                r.add_header(Header::from_bytes(&b"Content-Disposition"[..], &b"attachment; filename=\"DedupPrint_Logs.xlsx\""[..]).unwrap());
                add_sec_headers(&mut r);
                let _ = req.respond(r);
            } else {
                let data = crate::log::export_text(false, src_opt, q_opt);
                let mut r = Response::from_string(data);
                r.add_header(Header::from_bytes(&b"Content-Type"[..], &b"text/plain; charset=utf-8"[..]).unwrap());
                r.add_header(Header::from_bytes(&b"Content-Disposition"[..], &b"attachment; filename=\"DedupPrint_Logs.txt\""[..]).unwrap());
                add_sec_headers(&mut r);
                let _ = req.respond(r);
            }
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
            preserve_server_fields(&mut next, &cur);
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
            preserve_server_fields(&mut next, &cur);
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
        (Method::Post, "/api/unlock-one") => {
            let body = read_body(&mut req);
            let key = serde_json::from_str::<ReprintReq>(&body).map(|x| x.sha_key).unwrap_or_default();
            let _ = req.respond(json_resp(200, serde_json::json!({"message": gate.unlock_job(&key)}), None));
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
