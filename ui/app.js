(() => {
  "use strict";

  const TAURI = window.__TAURI__;
  const invoke = TAURI.core.invoke;
  const $ = (id) => document.getElementById(id);

  let snapshot = null;
  let settings = null;
  let lang = (navigator.language || "en").toLowerCase().startsWith("ja") ? "ja" : "en";
  let pendingDirs = [];
  let clearToken = false;

  // ------------------------------------------------------------ i18n

  function t(key, vars) {
    const table = window.I18N[lang] || window.I18N.en;
    let s = table[key] ?? window.I18N.en[key] ?? key;
    if (vars) for (const [k, v] of Object.entries(vars)) s = s.replace(`{${k}}`, v);
    return s;
  }

  function applyStaticI18n() {
    document.documentElement.lang = lang;
    document.querySelectorAll("[data-i18n]").forEach((el) => (el.textContent = t(el.dataset.i18n)));
    document.querySelectorAll("[data-i18n-title]").forEach((el) => (el.title = t(el.dataset.i18nTitle)));
    document.querySelectorAll("[data-i18n-placeholder]").forEach((el) => (el.placeholder = t(el.dataset.i18nPlaceholder)));
  }

  // ------------------------------------------------------------ formatting

  const esc = (s) =>
    String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

  function duration(ms) {
    if (ms == null || !isFinite(ms) || ms < 0) return "–";
    const s = Math.floor(ms / 1000);
    const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = s % 60;
    if (h) return `${h}:${String(m).padStart(2, "0")}:${String(sec).padStart(2, "0")}`;
    return `${m}:${String(sec).padStart(2, "0")}`;
  }

  function ago(iso) {
    if (!iso) return "";
    const s = Math.max(0, Math.round((Date.now() - Date.parse(iso)) / 1000));
    if (s < 5) return t("justNow");
    if (s < 60) return t("secAgo", { n: s });
    if (s < 3600) return t("minAgo", { n: Math.floor(s / 60) });
    if (s < 86400) return t("hourAgo", { n: Math.floor(s / 3600) });
    return t("dayAgo", { n: Math.floor(s / 86400) });
  }

  function resultLabel(r) {
    if (!r) return "";
    const table = (window.I18N[lang] || {}).results || {};
    return table[String(r).toLowerCase()] || r;
  }

  const absTime = (iso) => (iso ? new Date(iso).toLocaleString(lang) : "");

  function resultClass(r) {
    const v = String(r || "").toLowerCase();
    if (v === "succeeded" || v === "success") return "ok";
    if (["failed", "failure", "interrupted", "abandoned"].includes(v)) return "fail";
    if (v === "canceled" || v === "cancelled") return "cancel";
    if (v === "skipped") return "skip";
    return "neutral";
  }

  const ICONS = {
    ok: '<svg viewBox="0 0 16 16"><path d="M13.78 4.22a.75.75 0 0 1 0 1.06l-7.25 7.25a.75.75 0 0 1-1.06 0L2.22 9.28a.75.75 0 0 1 1.06-1.06L6 10.94l6.72-6.72a.75.75 0 0 1 1.06 0Z"/></svg>',
    fail: '<svg viewBox="0 0 16 16"><path d="M3.72 3.72a.75.75 0 0 1 1.06 0L8 6.94l3.22-3.22a.75.75 0 1 1 1.06 1.06L9.06 8l3.22 3.22a.75.75 0 1 1-1.06 1.06L8 9.06l-3.22 3.22a.75.75 0 0 1-1.06-1.06L6.94 8 3.72 4.78a.75.75 0 0 1 0-1.06Z"/></svg>',
    cancel: '<svg viewBox="0 0 16 16"><path d="M8 0a8 8 0 1 1 0 16A8 8 0 0 1 8 0ZM1.5 8a6.5 6.5 0 0 0 10.535 5.096L2.904 3.965A6.47 6.47 0 0 0 1.5 8Zm11.596 4.035A6.5 6.5 0 0 0 3.965 2.904Z"/></svg>',
    skip: '<svg viewBox="0 0 16 16"><path d="M2 8a.75.75 0 0 1 .75-.75h10.5a.75.75 0 0 1 0 1.5H2.75A.75.75 0 0 1 2 8Z"/></svg>',
    neutral: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="3"/></svg>',
    pending: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="5.5" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>',
    running: '<svg viewBox="0 0 16 16" class="spin"><path d="M8 1.5a6.5 6.5 0 1 0 6.5 6.5.75.75 0 0 1 1.5 0 8 8 0 1 1-8-8 .75.75 0 0 1 0 1.5Z"/></svg>',
    link: '<svg viewBox="0 0 16 16"><path d="M3.75 2h3.5a.75.75 0 0 1 0 1.5h-3.5a.25.25 0 0 0-.25.25v8.5c0 .138.112.25.25.25h8.5a.25.25 0 0 0 .25-.25v-3.5a.75.75 0 0 1 1.5 0v3.5A1.75 1.75 0 0 1 12.25 14h-8.5A1.75 1.75 0 0 1 2 12.25v-8.5C2 2.784 2.784 2 3.75 2Zm6.854-1h4.146a.25.25 0 0 1 .25.25v4.146a.25.25 0 0 1-.427.177L13.03 4.03 9.28 7.78a.751.751 0 0 1-1.042-.018.751.751 0 0 1-.018-1.042l3.75-3.75-1.543-1.543A.25.25 0 0 1 10.604 1Z"/></svg>',
    folder: '<svg viewBox="0 0 16 16"><path d="M1.75 1A1.75 1.75 0 0 0 0 2.75v10.5C0 14.216.784 15 1.75 15h12.5A1.75 1.75 0 0 0 16 13.25v-8.5A1.75 1.75 0 0 0 14.25 3H7.5a.25.25 0 0 1-.2-.1l-.9-1.2C6.07 1.26 5.55 1 5 1H1.75Z"/></svg>',
    log: '<svg viewBox="0 0 16 16"><path d="M0 1.75C0 .784.784 0 1.75 0h12.5C15.216 0 16 .784 16 1.75v12.5A1.75 1.75 0 0 1 14.25 16H1.75A1.75 1.75 0 0 1 0 14.25Zm1.75-.25a.25.25 0 0 0-.25.25v12.5c0 .138.112.25.25.25h12.5a.25.25 0 0 0 .25-.25V1.75a.25.25 0 0 0-.25-.25ZM7 4.75A.75.75 0 0 1 7.75 4h4.5a.75.75 0 0 1 0 1.5h-4.5A.75.75 0 0 1 7 4.75Zm.75 2.75h4.5a.75.75 0 0 1 0 1.5h-4.5a.75.75 0 0 1 0-1.5Zm0 3.5h4.5a.75.75 0 0 1 0 1.5h-4.5a.75.75 0 0 1 0-1.5ZM4 5a1 1 0 1 1 0-2 1 1 0 0 1 0 2Zm0 3.5a1 1 0 1 1 0-2 1 1 0 0 1 0 2ZM4 12a1 1 0 1 1 0-2 1 1 0 0 1 0 2Z"/></svg>',
  };

  // ------------------------------------------------------------ rendering

  function overall(s) {
    const rs = (s?.runners || []).filter((r) => !r.error);
    if (!rs.length) return { cls: "none", text: t("noRunners") };
    const busy = rs.filter((r) => r.state === "busy").length;
    const off = rs.filter((r) => r.state === "offline").length;
    if (busy) return { cls: "busy", text: t("nBusy", { n: busy }) + (off ? " · " + t("someOffline", { n: off }) : "") };
    if (off === rs.length) return { cls: "offline", text: t("offline") };
    const latest = rs.map((r) => r.recentJobs[0]).filter(Boolean)
      .sort((a, b) => Date.parse(b.finishedAt || b.startedAt || 0) - Date.parse(a.finishedAt || a.startedAt || 0))[0];
    if (latest && resultClass(latest.result) === "fail") return { cls: "fail", text: t("lastFailed") };
    if (off) return { cls: "offline", text: t("someOffline", { n: off }) };
    return { cls: "idle", text: t("allIdle") };
  }

  function stepIcon(step) {
    if (step.status === "running") return ICONS.running;
    if (step.status === "pending") return ICONS.pending;
    return ICONS[resultClass(step.result || "succeeded")];
  }

  function progressOf(job) {
    const steps = job.steps || [];
    if (job.stepsSource === "api") {
      const done = steps.filter((s) => s.status === "completed").length;
      return { done, total: steps.length };
    }
    const main = steps.filter((s) => !/^Post /.test(s.name));
    const done = main.filter((s) => s.status === "completed").length;
    return { done, total: Math.max(job.plannedSteps || 0, main.length) || null };
  }

  function linkButton(url, label, cls = "") {
    if (!url) return "";
    return `<button class="link-btn ${cls}" data-url="${esc(url)}">${ICONS.link}<span>${esc(label)}</span></button>`;
  }

  function renderJob(job) {
    const p = progressOf(job);
    const pct = p.total ? Math.min(100, Math.round((p.done / p.total) * 100)) : null;
    const meta = [job.repository, job.workflow && `${job.workflow}${job.runNumber ? " #" + job.runNumber : ""}`, job.refName, job.eventName]
      .filter(Boolean).map((m) => `<span>${esc(m)}</span>`).join("");
    const steps = (job.steps || []).map((s) => {
      const dur = s.startedAt ? (s.completedAt ? duration(Date.parse(s.completedAt) - Date.parse(s.startedAt)) : null) : null;
      const live = s.status === "running" && s.startedAt ? `<span class="tick" data-since="${esc(s.startedAt)}"></span>` : "";
      return `<li class="step ${esc(s.status)} r-${resultClass(s.result)}">
        <span class="step-icon">${stepIcon(s)}</span>
        <span class="step-name">${esc(s.name)}</span>
        <span class="step-dur">${dur ?? live}</span></li>`;
    }).join("");
    const source = job.stepsSource === "api" ? t("stepsFromApi") : t("stepsFromLog");
    return `
      <section class="job">
        <div class="job-head">
          <div class="job-title">
            <span class="label">${esc(t("currentJob"))}</span>
            <h3>${esc(job.name)}</h3>
            <div class="job-meta">${meta}</div>
          </div>
          <div class="job-elapsed">
            <span class="label">${esc(t("elapsed"))}</span>
            <span class="elapsed tick" data-since="${esc(job.startedAt || "")}"></span>
          </div>
        </div>
        <div class="progress ${pct == null ? "indeterminate" : ""}" role="progressbar" ${pct == null ? "" : `aria-valuenow="${pct}" aria-valuemin="0" aria-valuemax="100"`}>
          <div class="bar" style="width:${pct ?? 30}%"></div>
        </div>
        <div class="progress-text">
          <span>${p.total ? esc(t("stepsDone", { d: p.done, n: p.total })) : ""}</span>
          <span class="muted">${esc(t("steps"))}: ${esc(source)}</span>
        </div>
        ${steps ? `<ol class="steps">${steps}</ol>` : `<p class="muted">${esc(t("waitingForSteps"))}</p>`}
        ${job.apiError ? `<p class="banner warn small">${esc(job.apiError)}</p>` : ""}
        <div class="job-links">${linkButton(job.jobUrl, t("openJob"), "primary")}${linkButton(job.runUrl, t("openRun"))}</div>
      </section>`;
  }

  function renderHistory(jobs) {
    if (!jobs.length) return `<p class="muted small">${esc(t("noJobs"))}</p>`;
    return `<ul class="history">${jobs.map((j) => {
      const rc = resultClass(j.result);
      const dur = j.startedAt && j.finishedAt ? duration(Date.parse(j.finishedAt) - Date.parse(j.startedAt)) : "";
      const sub = [j.repository, j.workflow].filter(Boolean).map(esc).join(" · ");
      const attrs = j.runUrl ? `data-url="${esc(j.runUrl)}" tabindex="0" role="link"` : "";
      return `<li class="hist r-${rc} ${j.runUrl ? "clickable" : ""}" ${attrs} title="${esc(absTime(j.startedAt))}">
        <span class="hist-icon">${ICONS[rc]}</span>
        <span class="hist-main"><span class="hist-name">${esc(j.name)}</span>${sub ? `<span class="hist-sub">${sub}</span>` : ""}</span>
        <span class="hist-result">${esc(resultLabel(j.result))}</span>
        <span class="hist-time">${esc(ago(j.finishedAt || j.startedAt))}</span>
        <span class="hist-dur">${esc(dur)}</span>
      </li>`;
    }).join("")}</ul>`;
  }

  function renderRunner(r) {
    const stateText = t(r.state);
    let body = "";
    if (r.error) {
      body = `<p class="banner warn">${esc(r.error)}</p>`;
    } else if (r.currentJob) {
      body = renderJob(r.currentJob);
    } else if (r.state === "idle" || r.state === "unknown") {
      body = `<p class="status-line">${esc(t("listening"))}${r.lastMessageAt ? ` <span class="muted">· ${esc(t("since", { t: ago(r.lastMessageAt) }))}</span>` : ""}</p>`;
    } else if (r.state === "offline") {
      body = `<p class="status-line muted">${esc(t("offlineHint"))}</p>`;
    }
    const scope = r.githubUrl ? r.githubUrl.replace(/^https?:\/\/(www\.)?github\.com\//, "") : "";
    return `
      <article class="runner s-${esc(r.state)}" data-id="${esc(r.id)}">
        <header class="runner-head">
          <span class="dot"></span>
          <h2>${esc(r.name)}</h2>
          <span class="badge">${esc(stateText)}${r.stateUncertain ? ` <span class="q" title="${esc(t("uncertain"))}">?</span>` : ""}</span>
          <span class="spacer"></span>
          ${scope ? `<button class="chip" data-url="${esc(r.githubUrl)}" title="${esc(r.githubUrl)}">${esc(scope)}</button>` : ""}
          ${r.poolName && r.poolName !== "Default" ? `<span class="chip plain">${esc(r.poolName)}</span>` : ""}
        </header>
        <div class="runner-body">${body}</div>
        <div class="runner-history">
          <h4>${esc(t("recentJobs"))}</h4>
          ${renderHistory(r.recentJobs || [])}
        </div>
        <footer class="runner-foot">
          <span class="path" title="${esc(r.dir)}">${esc(r.dir)}</span>
          <button class="ghost" data-open-dir="${esc(r.id)}">${ICONS.folder}<span>${esc(t("openFolder"))}</span></button>
          <button class="ghost" data-open-diag="${esc(r.id)}">${ICONS.log}<span>${esc(t("openLogs"))}</span></button>
        </footer>
      </article>`;
  }

  function render() {
    const s = snapshot;
    const o = overall(s);
    $("overall-dot").className = `overall-dot ${o.cls}`;
    $("overall-text").textContent = o.text;
    $("warnings").innerHTML = (s?.warnings || []).filter((w) => !(s.runners.length === 0 && w.startsWith("No runner")))
      .map((w) => `<div class="banner warn">${esc(w)}</div>`).join("");
    const list = $("runners");
    if (!s) {
      list.innerHTML = "";
    } else if (!s.runners.length) {
      list.innerHTML = `<div class="empty">
        <h2>${esc(t("noRunnerTitle"))}</h2>
        <p>${esc(t("noRunnerBody"))}</p>
        <button class="primary" id="empty-settings">${esc(t("openSettings"))}</button></div>`;
      $("empty-settings").onclick = openSettings;
    } else {
      list.innerHTML = s.runners.map(renderRunner).join("");
    }
    tick();
  }

  function tick() {
    document.querySelectorAll(".tick").forEach((el) => {
      const since = el.dataset.since;
      el.textContent = since ? duration(Date.now() - Date.parse(since)) : "–";
    });
    if (snapshot) $("updated").textContent = t("updated", { t: ago(snapshot.updatedAt) });
  }

  // ------------------------------------------------------------ actions

  function openUrl(url) {
    invoke("open_url", { url }).catch(console.error);
  }

  document.addEventListener("click", (e) => {
    const el = e.target.closest("[data-url],[data-open-dir],[data-open-diag]");
    if (!el) return;
    if (el.dataset.url) openUrl(el.dataset.url);
    else invoke("open_runner_dir", { id: el.dataset.openDir || el.dataset.openDiag, diag: !!el.dataset.openDiag }).catch(console.error);
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && e.target.matches?.("li[data-url]")) openUrl(e.target.dataset.url);
  });

  $("btn-refresh").onclick = async () => {
    const b = $("btn-refresh");
    b.classList.add("spinning");
    setTimeout(() => b.classList.remove("spinning"), 600);
    await invoke("refresh");
  };

  // ------------------------------------------------------------ settings dialog

  function renderDirs() {
    $("s-dirs").innerHTML = pendingDirs.map((d, i) =>
      `<li><span title="${esc(d)}">${esc(d)}</span><button type="button" class="ghost small" data-remove="${i}">${esc(t("remove"))}</button></li>`).join("");
  }

  function tokenState() {
    const el = $("s-token-state");
    if (clearToken) el.textContent = t("tokenWillClear");
    else if (settings?.hasToken) el.textContent = t("tokenSet");
    else if (settings?.tokenFromEnv) el.textContent = t("tokenEnv");
    else el.textContent = t("tokenNone");
  }

  async function openSettings() {
    settings = await invoke("get_settings");
    const s = settings;
    pendingDirs = [...s.runnerDirs];
    clearToken = false;
    $("s-auto").checked = s.autoDiscover;
    $("s-token").value = "";
    $("s-token").placeholder = s.hasToken ? "••••••••" : t("tokenPlaceholder");
    $("s-n-finish").checked = s.notifyJobFinish;
    $("s-n-start").checked = s.notifyJobStart;
    $("s-n-offline").checked = s.notifyOffline;
    $("s-autostart").checked = s.autostart;
    $("s-interval").value = s.pollIntervalSecs;
    $("s-history").value = s.historyLen;
    $("s-lang").value = s.language;
    $("s-path").textContent = s.settingsPath ? t("settingsFile", { p: s.settingsPath }) + (s.version ? ` · v${s.version}` : "") : "";
    $("s-error").hidden = true;
    renderDirs();
    tokenState();
    $("settings-dialog").showModal();
  }

  $("btn-settings").onclick = openSettings;
  $("s-cancel").onclick = () => $("settings-dialog").close();
  $("s-dirs").onclick = (e) => {
    const i = e.target.dataset.remove;
    if (i != null) { pendingDirs.splice(Number(i), 1); renderDirs(); }
  };
  function addDir(d) {
    d = (d || "").trim().replace(/^"|"$/g, "");
    if (d && !pendingDirs.includes(d)) pendingDirs.push(d);
    renderDirs();
  }
  $("s-dir-add").onclick = () => { addDir($("s-dir-input").value); $("s-dir-input").value = ""; };
  $("s-dir-input").onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); $("s-dir-add").click(); } };
  $("s-dir-browse").onclick = async () => {
    if (!TAURI.dialog) return;
    const picked = await TAURI.dialog.open({ directory: true, multiple: false });
    if (picked) addDir(picked);
  };
  $("s-token-clear").onclick = () => { clearToken = true; $("s-token").value = ""; tokenState(); };
  $("s-token").oninput = () => { if ($("s-token").value) { clearToken = false; tokenState(); } };

  $("settings-form").onsubmit = async (e) => {
    e.preventDefault();
    const typed = $("s-token").value.trim();
    const input = {
      runnerDirs: pendingDirs,
      autoDiscover: $("s-auto").checked,
      githubToken: typed ? typed : clearToken ? "" : null,
      pollIntervalSecs: Number($("s-interval").value) || 2,
      historyLen: Number($("s-history").value) || 20,
      notifyJobStart: $("s-n-start").checked,
      notifyJobFinish: $("s-n-finish").checked,
      notifyOffline: $("s-n-offline").checked,
      language: $("s-lang").value,
      autostart: $("s-autostart").checked,
    };
    try {
      settings = await invoke("save_settings", { input });
      setLang(settings.resolvedLanguage);
      $("settings-dialog").close();
    } catch (err) {
      $("s-error").textContent = String(err);
      $("s-error").hidden = false;
    }
  };

  function setLang(l) {
    if (l && window.I18N[l]) lang = l;
    applyStaticI18n();
    render();
  }

  // ------------------------------------------------------------ start

  async function start() {
    applyStaticI18n();
    settings = await invoke("get_settings");
    lang = settings.resolvedLanguage || lang;
    applyStaticI18n();
    await TAURI.event.listen("snapshot", (ev) => { snapshot = ev.payload; render(); });
    snapshot = await invoke("get_snapshot");
    render();
    setInterval(tick, 1000);
  }

  start().catch((e) => {
    console.error(e);
    $("warnings").innerHTML = `<div class="banner warn">${esc(e)}</div>`;
  });
})();
