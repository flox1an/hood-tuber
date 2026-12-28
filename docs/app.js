(function () {
  const docs = window.HOODTUBER_DOCS || {};
  const OS_LIST = [
    { id: "macos", label: "macOS" },
    { id: "windows", label: "Windows" },
    { id: "linux", label: "Linux" },
  ];
  const pageMeta = {
    overview: { title: "Overview & Audio Modes", file: "setup/overview.md" },
    macos: { title: "macOS Setup Guide", file: "setup/macos.md" },
    windows: { title: "Windows Setup Guide", file: "setup/windows.md" },
    linux: { title: "Linux Setup Guide", file: "setup/linux.md" },
    models: { title: "Models & Gallery", file: "setup/models.md" },
    "create-with-ai": { title: "Create Your Own Model with AI", file: "setup/create-with-ai.md" },
    roadmap: { title: "Comparison & Roadmap", file: "setup/roadmap.md" },
  };

  function detectOs() {
    const saved = localStorage.getItem("hoodtuber-docs-os");
    if (saved && OS_LIST.some((o) => o.id === saved)) return saved;
    const ua = (navigator.userAgent || "").toLowerCase();
    if (ua.includes("win")) return "windows";
    if (ua.includes("linux") && !ua.includes("android")) return "linux";
    return "macos";
  }

  let activeOs = detectOs();

  function setOs(os) {
    if (!OS_LIST.some((o) => o.id === os)) return;
    activeOs = os;
    localStorage.setItem("hoodtuber-docs-os", os);
    syncOsUi();
  }

  function syncOsUi() {
    document.querySelectorAll(".os-global-switch .os-btn").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.os === activeOs);
    });
    document.querySelectorAll(".os-tabs").forEach((group) => {
      const hasActive = group.querySelector(`.os-panel[data-os="${activeOs}"]`);
      const target = hasActive
        ? activeOs
        : group.querySelector(".os-panel")?.dataset.os || "macos";
      group.querySelectorAll(".os-btn").forEach((btn) => {
        btn.classList.toggle("active", btn.dataset.os === target);
      });
      group.querySelectorAll(".os-panel").forEach((panel) => {
        panel.classList.toggle("active", panel.dataset.os === target);
      });
    });
  }

  function esc(str) {
    return str
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;");
  }

  function slugify(str) {
    return str
      .toLowerCase()
      .replace(/<[^>]+>/g, "")
      .replace(/[^\w\u00c0-\u024f]+/g, "-")
      .replace(/^-|-$/g, "");
  }

  function inline(text) {
    let out = esc(text);
    out = out.replace(/!\[([^\]]*)\]\(([^)]+)\)/g, (_, alt, src) => {
      const clean = src.replace(/^\.\.\//, "");
      return `<figure class="doc-figure"><img src="${clean}" alt="${alt}" loading="lazy" />${alt ? `<figcaption>${alt}</figcaption>` : ""}</figure>`;
    });
    out = out.replace(/`([^`]+)`/g, (_, c) => `<code>${c}</code>`);
    out = out.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
    out = out.replace(/\*([^*]+)\*/g, "<em>$1</em>");
    out = out.replace(/\[([^\]]+)\]\(([^)]+)\)/g, (_, label, href) => {
      if (href.endsWith(".md") && !href.startsWith("http")) {
        const key = href.replace(/^\.\//, "").replace(/\.md$/, "");
        if (pageMeta[key]) return `<a href="#${key}">${label}</a>`;
      }
      const ext = href.startsWith("http") ? ' target="_blank" rel="noopener"' : "";
      return `<a href="${href}"${ext}>${label}</a>`;
    });
    return out;
  }

  function renderOsTabs(lines, startIdx) {
    let i = startIdx + 1;
    const sections = {};
    let current = null;
    while (i < lines.length && lines[i].trim() !== ":::") {
      const marker = lines[i].trim().match(/^@(macos|windows|linux)$/);
      if (marker) {
        current = marker[1];
        sections[current] = [];
      } else if (current) {
        sections[current].push(lines[i]);
      }
      i++;
    }
    const nextIdx = i < lines.length ? i + 1 : i;
    const available = OS_LIST.filter((o) => sections[o.id] && sections[o.id].length > 0);
    const tabs = available
      .map((o) => `<button type="button" class="os-btn" data-os="${o.id}">${o.label}</button>`)
      .join("");
    const panels = available
      .map((o) => {
        const raw = sections[o.id].join("\n").trim();
        const inner = renderMarkdown(raw, true).html;
        const onlyCode = raw.startsWith("```") && raw.endsWith("```");
        const body = onlyCode ? inner : `<div class="os-panel-body">${inner}</div>`;
        return `<div class="os-panel" data-os="${o.id}">${body}</div>`;
      })
      .join("");
    return {
      html: `<div class="os-tabs"><div class="os-tabs-head"><div class="os-tabs-bar" role="tablist">${tabs}</div></div>${panels}</div>`,
      nextIdx,
    };
  }

  function renderMarkdown(md, skipToc) {
    const lines = md.replace(/\r\n/g, "\n").split("\n");
    const html = [];
    const toc = [];
    let i = 0;

    while (i < lines.length) {
      const line = lines[i];

      if (line.trim() === ":::os") {
        const block = renderOsTabs(lines, i);
        html.push(block.html);
        i = block.nextIdx;
        continue;
      }

      if (line.startsWith("```")) {
        const lang = line.slice(3).trim();
        const buf = [];
        i++;
        while (i < lines.length && !lines[i].startsWith("```")) {
          buf.push(lines[i]);
          i++;
        }
        i++;
        const code = esc(buf.join("\n"));
        html.push(
          `<div class="code-wrap"><button class="copy-btn" type="button">Copy</button><pre><code class="lang-${esc(lang)}">${code}</code></pre></div>`
        );
        continue;
      }

      if (/^\|.+\|$/.test(line) && i + 1 < lines.length && /^\|[\s:|-]+\|$/.test(lines[i + 1])) {
        const head = line.slice(1, -1).split("|").map((c) => `<th>${inline(c.trim())}</th>`).join("");
        i += 2;
        const rows = [];
        while (i < lines.length && /^\|.+\|$/.test(lines[i])) {
          const cells = lines[i].slice(1, -1).split("|").map((c) => `<td>${inline(c.trim())}</td>`).join("");
          rows.push(`<tr>${cells}</tr>`);
          i++;
        }
        html.push(`<div class="table-wrap"><table><thead><tr>${head}</tr></thead><tbody>${rows.join("")}</tbody></table></div>`);
        continue;
      }

      const heading = line.match(/^(#{1,3})\s+(.*)$/);
      if (heading) {
        const level = heading[1].length;
        const raw = heading[2].trim();
        const id = slugify(raw);
        html.push(`<h${level} id="${id}">${inline(raw)}</h${level}>`);
        if (!skipToc && level >= 2) toc.push({ level, id, text: raw });
        i++;
        continue;
      }

      if (line.startsWith("> ")) {
        const buf = [];
        while (i < lines.length && lines[i].startsWith("> ")) {
          buf.push(lines[i].slice(2));
          i++;
        }
        html.push(`<blockquote><p>${inline(buf.join(" "))}</p></blockquote>`);
        continue;
      }

      if (/^\s*[-*]\s+/.test(line)) {
        const items = [];
        while (i < lines.length && /^\s*[-*]\s+/.test(lines[i])) {
          items.push(`<li>${inline(lines[i].replace(/^\s*[-*]\s+/, ""))}</li>`);
          i++;
        }
        html.push(`<ul>${items.join("")}</ul>`);
        continue;
      }

      if (/^\s*\d+\.\s+/.test(line)) {
        const items = [];
        while (i < lines.length && /^\s*\d+\.\s+/.test(lines[i])) {
          items.push(`<li>${inline(lines[i].replace(/^\s*\d+\.\s+/, ""))}</li>`);
          i++;
        }
        html.push(`<ol>${items.join("")}</ol>`);
        continue;
      }

      if (line.trim() === "") {
        i++;
        continue;
      }

      const para = [];
      while (
        i < lines.length &&
        lines[i].trim() !== "" &&
        lines[i].trim() !== ":::os" &&
        !lines[i].startsWith("```") &&
        !lines[i].startsWith("#") &&
        !lines[i].startsWith("> ") &&
        !/^\s*[-*]\s+/.test(lines[i]) &&
        !/^\s*\d+\.\s+/.test(lines[i]) &&
        !/^\|.+\|$/.test(lines[i])
      ) {
        para.push(lines[i]);
        i++;
      }
      html.push(`<p>${inline(para.join(" "))}</p>`);
    }

    return { html: html.join("\n"), toc };
  }

  function renderCards(activeKey) {
    const cards = document.getElementById("platform-cards");
    if (activeKey !== "overview") {
      cards.innerHTML = "";
      cards.style.display = "none";
      return;
    }
    cards.style.display = "grid";
    cards.innerHTML = `
      <a class="platform-card" href="#macos">
        <h3>macOS <span class="pill pill-ok">Active</span></h3>
        <p>Apple Silicon, Metal, Syphon &amp; Keychain.</p>
      </a>
      <a class="platform-card" href="#windows">
        <h3>Windows <span class="pill pill-ok">Active</span></h3>
        <p>DirectX 12, Spout2, Credential Manager &amp; Hotkeys.</p>
      </a>
      <a class="platform-card" href="#linux">
        <h3>Linux <span class="pill pill-ok">Active</span></h3>
        <p>Vulkan, Window Capture, obs-vkcapture &amp; Secret Service.</p>
      </a>
    `;
  }

  function wireInteractiveControls() {
    document.querySelectorAll(".copy-btn").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const code = btn.nextElementSibling?.textContent || "";
        try {
          await navigator.clipboard.writeText(code);
          btn.textContent = "Copied!";
        } catch {
          btn.textContent = "Copy";
        }
        setTimeout(() => (btn.textContent = "Copy"), 1400);
      });
    });

    document.querySelectorAll(".os-tabs .os-btn").forEach((btn) => {
      btn.addEventListener("click", () => setOs(btn.dataset.os));
    });
  }

  function showPage(rawKey) {
    const key = pageMeta[rawKey] ? rawKey : "overview";
    const md = docs[key] || "# Guide not found";
    const { html, toc } = renderMarkdown(md, false);

    document.getElementById("doc-article").innerHTML = html;
    document.getElementById("footer-file").textContent = pageMeta[key].file;
    document.title = `${pageMeta[key].title} — HoodTuber Docs`;

    renderCards(key);

    document.querySelectorAll(".nav-link[data-page]").forEach((el) => {
      el.classList.toggle("active", el.dataset.page === key);
    });

    document.getElementById("toc-list").innerHTML = toc
      .map((item) => `<a href="#${item.id}" class="lvl-${item.level}">${esc(item.text)}</a>`)
      .join("");

    document.getElementById("sidebar").classList.remove("open");
    wireInteractiveControls();
    syncOsUi();
    window.scrollTo({ top: 0 });
  }

  function handleHash() {
    const hash = location.hash.replace(/^#/, "");
    if (!hash || pageMeta[hash]) {
      showPage(hash || "overview");
      return;
    }
    const target = document.getElementById(hash);
    if (target) target.scrollIntoView({ behavior: "smooth" });
  }

  function setupSearch() {
    const input = document.getElementById("search-input");
    const box = document.getElementById("search-results");
    input.addEventListener("input", () => {
      const q = input.value.trim().toLowerCase();
      if (!q) {
        box.hidden = true;
        box.innerHTML = "";
        return;
      }
      const hits = [];
      for (const [key, meta] of Object.entries(pageMeta)) {
        const text = (docs[key] || "").replace(/[#`*:]|@(macos|windows|linux)/g, "");
        const idx = text.toLowerCase().indexOf(q);
        if (idx !== -1) {
          const start = Math.max(0, idx - 40);
          const snippet = text.slice(start, idx + 80).replace(/\n/g, " ");
          hits.push({ key, title: meta.title, snippet });
        }
      }
      box.hidden = false;
      box.innerHTML = hits.length
        ? hits
            .map(
              (h) =>
                `<a class="search-hit" href="#${h.key}"><strong>${esc(h.title)}</strong><small>…${esc(h.snippet)}…</small></a>`
            )
            .join("")
        : '<div class="search-hit"><small>No matches found.</small></div>';
    });
  }

  function setupTheme() {
    const saved = localStorage.getItem("hoodtuber-docs-theme");
    if (saved) document.documentElement.dataset.theme = saved;
    document.getElementById("theme-toggle").addEventListener("click", () => {
      const next = document.documentElement.dataset.theme === "light" ? "dark" : "light";
      document.documentElement.dataset.theme = next;
      localStorage.setItem("hoodtuber-docs-theme", next);
    });
  }

  document.querySelectorAll(".os-global-switch .os-btn").forEach((btn) => {
    btn.addEventListener("click", () => setOs(btn.dataset.os));
  });

  document.getElementById("menu-toggle").addEventListener("click", () => {
    document.getElementById("sidebar").classList.toggle("open");
  });

  window.addEventListener("hashchange", handleHash);
  setupSearch();
  setupTheme();
  handleHash();
})();
