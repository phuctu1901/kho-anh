/* Configuration & release constants (update TODOs when hosting on a separate CDN or GitHub Releases) */
const DOWNLOAD_CONFIG = {
  version: '0.1.0',
  windowsInstallerFilename: 'KhoAnh-Setup-0.1.0-x64-full-ai.exe',
  windowsInstallerLocalUrl: '/downloads/KhoAnh-Setup-0.1.0-x64-full-ai.exe',
  // TODO: Switch primary download URL to GitHub Releases or Software Hub CDN if hosting landing as static-only HTML
  TODO_PUBLIC_WINDOWS_RELEASE_URL:
    'https://github.com/phuctu1901/czkawka-kho-anh/releases/latest/download/KhoAnh-Setup-0.1.0-x64-full-ai.exe',
  windowsInstallerFallbackSize: '1,61 GiB',
  windowsInstallerFallbackSha256:
    '3fd44f1a3c37e9bb7f339b66ae3ef52cbfa86dc445277c97e5597f29b209c7b5',
  krokietFilename: 'Krokiet-kho-anh-windows-x64.exe',
  krokietLocalUrl: '/downloads/Krokiet-kho-anh-windows-x64.exe',
  TODO_MACOS_DMG_URL: '',
};

/* Vector artwork plates for the interactive Kho Anh window (synthetic demo data, zero fake photos) */
const DEMO_ASSETS = [
  {
    id: 101,
    title: 'Hoàng hôn Cửa Đại',
    date: '28 Th12, 2026',
    year: '2026',
    span: '5',
    badge: 'Live',
    tags: ['bãi biển lúc hoàng hôn', 'biển', 'hoàng hôn', 'mặt trời', 'cửa đại'],
    svg: `<svg viewBox="0 0 400 260" preserveAspectRatio="xMidYMid slice" class="tile-art" aria-hidden="true">
      <defs>
        <linearGradient id="g-sunset" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="#353d7a"/>
          <stop offset="45%" stop-color="#c9654c"/>
          <stop offset="72%" stop-color="#f0a860"/>
          <stop offset="73%" stop-color="#223659"/>
          <stop offset="100%" stop-color="#111c33"/>
        </linearGradient>
      </defs>
      <rect width="400" height="260" fill="url(#g-sunset)"/>
      <circle cx="248" cy="148" r="34" fill="#ffdca8" opacity="0.95"/>
      <ellipse cx="248" cy="204" rx="76" ry="8" fill="#f5b971" opacity="0.45"/>
      <ellipse cx="248" cy="224" rx="48" ry="5" fill="#ffdca8" opacity="0.35"/>
      <path d="M0 188 Q90 176 170 190 L0 194 Z" fill="#17223b"/>
    </svg>`,
  },
  {
    id: 102,
    title: 'Lều sương sớm Đà Lạt',
    date: '14 Th11, 2026',
    year: '2026',
    span: '4',
    badge: '0:08',
    tags: ['cắm trại rừng thông', 'đà lạt', 'rừng thông', 'lều', 'sương'],
    svg: `<svg viewBox="0 0 340 260" preserveAspectRatio="xMidYMid slice" class="tile-art" aria-hidden="true">
      <defs>
        <linearGradient id="g-pine" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="#203838"/>
          <stop offset="60%" stop-color="#4e746b"/>
          <stop offset="100%" stop-color="#1c2c27"/>
        </linearGradient>
      </defs>
      <rect width="340" height="260" fill="url(#g-pine)"/>
      <rect y="142" width="340" height="34" fill="#d9e6df" opacity="0.22"/>
      <polygon points="48,68 18,178 78,178" fill="#182b26"/>
      <polygon points="96,82 68,182 124,182" fill="#1f3630"/>
      <polygon points="274,60 240,180 308,180" fill="#162823"/>
      <polygon points="178,136 130,214 226,214" fill="#e09145"/>
      <polygon points="178,136 162,214 194,214" fill="#ffd18c"/>
    </svg>`,
  },
  {
    id: 103,
    title: 'Bánh nến sinh nhật Bố',
    date: '02 Th09, 2025',
    year: '2025',
    span: '3',
    badge: '',
    tags: ['sinh nhật gia đình', 'bánh', 'gia đình', 'nến', 'tiệc'],
    svg: `<svg viewBox="0 0 260 260" preserveAspectRatio="xMidYMid slice" class="tile-art" aria-hidden="true">
      <rect width="260" height="260" fill="#2c1e1a"/>
      <circle cx="130" cy="112" r="78" fill="#8c4b2b" opacity="0.32"/>
      <rect x="64" y="148" width="132" height="58" rx="10" fill="#f3dfc8"/>
      <rect x="64" y="148" width="132" height="18" rx="8" fill="#d67a5c"/>
      <rect x="102" y="114" width="8" height="34" fill="#accbfa"/>
      <rect x="126" y="110" width="8" height="38" fill="#accbfa"/>
      <rect x="150" y="114" width="8" height="34" fill="#accbfa"/>
      <ellipse cx="106" cy="105" rx="5" ry="9" fill="#ffd36e"/>
      <ellipse cx="130" cy="101" rx="5" ry="9" fill="#ffd36e"/>
      <ellipse cx="154" cy="105" rx="5" ry="9" fill="#ffd36e"/>
    </svg>`,
  },
  {
    id: 104,
    title: 'Biên lai điện nước T10',
    date: '19 Th10, 2025',
    year: '2025',
    span: '3',
    badge: 'PNG',
    tags: ['biên lai chuyển khoản', 'tài liệu', 'chụp màn hình', 'hoá đơn'],
    svg: `<svg viewBox="0 0 260 260" preserveAspectRatio="xMidYMid slice" class="tile-art" aria-hidden="true">
      <rect width="260" height="260" fill="#dfe3ee"/>
      <rect x="52" y="24" width="156" height="212" rx="10" fill="#ffffff"/>
      <circle cx="130" cy="62" r="16" fill="#2a7330" opacity="0.18"/>
      <path d="M123 62 l5 5 l10 -10" stroke="#2a7330" stroke-width="3" fill="none" stroke-linecap="round"/>
      <rect x="76" y="94" width="108" height="9" rx="4" fill="#4250af" opacity="0.75"/>
      <rect x="76" y="118" width="84" height="7" rx="3" fill="#b7bccb"/>
      <rect x="76" y="136" width="96" height="7" rx="3" fill="#b7bccb"/>
      <rect x="76" y="154" width="72" height="7" rx="3" fill="#b7bccb"/>
      <rect x="76" y="184" width="108" height="22" rx="6" fill="#eef0f7"/>
    </svg>`,
  },
  {
    id: 105,
    title: 'Chiều biển Mỹ Khê',
    date: '21 Th07, 2024',
    year: '2024',
    span: '5',
    badge: 'Motion',
    tags: ['bãi biển lúc hoàng hôn', 'biển', 'mỹ khê', 'đà nẵng', 'sóng'],
    svg: `<svg viewBox="0 0 400 260" preserveAspectRatio="xMidYMid slice" class="tile-art" aria-hidden="true">
      <defs>
        <linearGradient id="g-sea2" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stop-color="#274073"/>
          <stop offset="52%" stop-color="#db7b5b"/>
          <stop offset="100%" stop-color="#1c3554"/>
        </linearGradient>
      </defs>
      <rect width="400" height="260" fill="url(#g-sea2)"/>
      <circle cx="136" cy="116" r="26" fill="#ffe4b5"/>
      <path d="M0 176 C110 162, 240 188, 400 170 L400 260 L0 260 Z" fill="#17304d"/>
      <path d="M0 206 C130 194, 260 218, 400 202 L400 260 L0 260 Z" fill="#23486e"/>
      <path d="M24 218 Q130 208 242 222" stroke="#ffd8a6" stroke-width="2.5" fill="none" opacity="0.55"/>
    </svg>`,
  },
  {
    id: 106,
    title: 'Đồi thông Mang Đen',
    date: '05 Th04, 2023',
    year: '2023',
    span: '4',
    badge: 'HEIC',
    tags: ['cắm trại rừng thông', 'gia đình', 'rừng thông', 'núi', 'mang đen'],
    svg: `<svg viewBox="0 0 340 260" preserveAspectRatio="xMidYMid slice" class="tile-art" aria-hidden="true">
      <rect width="340" height="260" fill="#283d47"/>
      <path d="M0 156 L96 92 L188 148 L266 84 L340 138 L340 260 L0 260 Z" fill="#3a595c"/>
      <path d="M0 184 L124 128 L236 178 L340 132 L340 260 L0 260 Z" fill="#1e3333"/>
      <circle cx="74" cy="64" r="18" fill="#f3e3c3" opacity="0.88"/>
    </svg>`,
  },
];

const DEMO_PEOPLE = [
  { name: 'Mẹ', count: '1.420 ảnh', color: '#4250af', bg: '#e6e9f8' },
  { name: 'Bố', count: '986 ảnh', color: '#2a7330', bg: '#e3f1e5' },
  { name: 'Bé Minh', count: '3.812 ảnh', color: '#8a5300', bg: '#f8ecd9' },
  { name: 'Ông Nội', count: '418 ảnh', color: '#455a64', bg: '#e4eaee' },
];

(function initKhoAnhLanding() {
  const state = {
    view: 'photos',
    query: '',
    year: '',
    offline: false,
    selected: new Set([101]),
  };

  const toastEl = document.getElementById('toast');
  let toastTimer = null;

  function showToast(message) {
    if (!toastEl) return;
    toastEl.textContent = message;
    toastEl.setAttribute('data-open', 'true');
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastEl.setAttribute('data-open', 'false');
    }, 2800);
  }

  /* Theme switcher */
  const themeBtn = document.getElementById('theme-toggle');
  if (themeBtn) {
    themeBtn.addEventListener('click', () => {
      const root = document.documentElement;
      const next = root.getAttribute('data-theme') === 'dark' ? 'light' : 'dark';
      root.setAttribute('data-theme', next);
      try {
        localStorage.setItem('kho-anh-landing.theme', next);
      } catch (_) {}
    });
  }

  /* Copy SHA-256 buttons */
  document.querySelectorAll('[data-copy-target]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const targetId = btn.getAttribute('data-copy-target');
      const target = targetId ? document.getElementById(targetId) : null;
      const text = target ? target.textContent.trim() : '';
      if (!text) return;
      try {
        await navigator.clipboard.writeText(text);
        const prev = btn.textContent;
        btn.setAttribute('data-copied', 'true');
        btn.textContent = 'Đã chép';
        showToast('Đã sao chép mã SHA-256 vào bộ nhớ tạm');
        setTimeout(() => {
          btn.removeAttribute('data-copied');
          btn.textContent = prev;
        }, 2000);
      } catch (_) {
        showToast('Hãy bôi đen mã SHA-256 và nhấn Ctrl+C');
      }
    });
  });

  /* Live release metadata probe (/api/release-info when served via serve.py) */
  async function hydrateReleaseMetadata() {
    try {
      const res = await fetch('/api/release-info', { cache: 'no-store' });
      if (!res.ok) return;
      const data = await res.json();
      const mainAsset = data.assets && data.assets[DOWNLOAD_CONFIG.windowsInstallerFilename];
      if (mainAsset && mainAsset.available) {
        const sizeEl = document.getElementById('release-size');
        const badgeEl = document.getElementById('card-size-badge');
        const heroSha = document.getElementById('hero-sha256');
        const cardSha = document.getElementById('card-sha256');
        const pillEl = document.getElementById('release-status-pill');

        if (sizeEl && mainAsset.sizeLabel) sizeEl.textContent = mainAsset.sizeLabel;
        if (badgeEl && mainAsset.sizeLabel) badgeEl.textContent = `${mainAsset.sizeLabel} · x64`;
        if (heroSha && mainAsset.sha256) heroSha.textContent = mainAsset.sha256;
        if (cardSha && mainAsset.sha256) cardSha.textContent = mainAsset.sha256;
        if (pillEl) pillEl.textContent = 'Sẵn sàng tải trực tiếp (.exe)';

        document.querySelectorAll('[data-download-main]').forEach((a) => {
          a.setAttribute('href', mainAsset.url);
        });
      }
      const krokiet = data.assets && data.assets[DOWNLOAD_CONFIG.krokietFilename];
      if (krokiet && krokiet.available) {
        const kSize = document.getElementById('krokiet-size');
        const kBtn = document.getElementById('krokiet-download-btn');
        if (kSize && krokiet.sizeLabel) kSize.textContent = krokiet.sizeLabel;
        if (kBtn) kBtn.setAttribute('href', krokiet.url);
      }
    } catch (_) {
      /* Static hosting without /api/release-info falls back cleanly to embedded values */
    }
  }

  /* Interactive Kho Anh demo window */
  const stageContent = document.getElementById('demo-stage-content');
  const stageTitle = document.getElementById('demo-stage-title');
  const stageSub = document.getElementById('demo-stage-sub');
  const searchInput = document.getElementById('demo-search-input');
  const searchClear = document.getElementById('demo-search-clear');
  const selectionPill = document.getElementById('demo-selection-pill');
  const scrubber = document.getElementById('demo-scrubber');
  const driveToggle = document.getElementById('drive-toggle');
  const activityBox = document.getElementById('demo-activity');
  const activityTitle = document.getElementById('demo-activity-title');
  const activityPct = document.getElementById('demo-activity-pct');
  const activitySub = document.getElementById('demo-activity-sub');

  function updateSelectionPill() {
    if (!selectionPill) return;
    if (state.view === 'photos' && state.selected.size > 0) {
      selectionPill.hidden = false;
      selectionPill.textContent = `Đã chọn ${state.selected.size} ảnh`;
    } else {
      selectionPill.hidden = true;
    }
  }

  function updateDriveActivity() {
    if (!activityBox) return;
    activityBox.setAttribute('data-offline', state.offline ? 'true' : 'false');
    if (state.offline) {
      activityTitle.textContent = 'Ổ D:\\Ảnh đang rút';
      activityPct.textContent = 'Ngoại tuyến';
      activitySub.textContent = 'Vẫn xem được ảnh thu nhỏ & tìm kiếm';
    } else {
      activityTitle.textContent = 'Đang theo dõi D:\\Ảnh';
      activityPct.textContent = '30.193 tệp';
      activitySub.textContent = 'Chỉ mục & khuôn mặt đã đồng bộ';
    }
  }

  function renderPhotosStage() {
    const q = state.query.trim().toLowerCase();
    const filtered = DEMO_ASSETS.filter((item) => {
      if (state.year && item.year !== state.year) return false;
      if (!q) return true;
      return (
        item.title.toLowerCase().includes(q) ||
        item.tags.some((tag) => tag.includes(q) || q.includes(tag))
      );
    });

    if (q) {
      stageTitle.textContent = `Kết quả AI cho “${state.query.trim()}”`;
      stageSub.textContent = `Tìm thấy ${filtered.length} mục khớp ngữ nghĩa tiếng Việt trên máy (SigLIP2 · 28 ms)`;
    } else if (state.year) {
      stageTitle.textContent = `Năm ${state.year}`;
      stageSub.textContent = state.offline
        ? 'Ổ SSD rời đang rút — hiển thị từ bộ đệm ảnh thu nhỏ trên máy'
        : 'Bấm vào ảnh để chọn thử, hoặc chọn một câu tìm kiếm tiếng Việt ở phía trên';
    } else {
      stageTitle.textContent = 'Dòng thời gian · 2023 – 2026';
      stageSub.textContent = state.offline
        ? 'Ổ SSD rời đang rút — bạn vẫn lướt và tìm kiếm toàn bộ chỉ mục bình thường'
        : 'Bấm vào từng ảnh để thử thao tác chọn kiểu Immich, hoặc gõ mô tả vào ô tìm kiếm';
    }

    if (filtered.length === 0) {
      stageContent.innerHTML = `
        <div class="phone-box">
          <h4>Không có ảnh minh hoạ khớp với “${state.query.replace(/[<>&"]/g, '')}”</h4>
          <p>Hãy thử các gợi ý như “bãi biển lúc hoàng hôn”, “cắm trại rừng thông”, “sinh nhật gia đình” hoặc “biên lai chuyển khoản”.</p>
        </div>
      `;
      return;
    }

    const wall = document.createElement('div');
    wall.className = 'photo-wall';
    filtered.forEach((item) => {
      const isSelected = state.selected.has(item.id);
      const tile = document.createElement('button');
      tile.type = 'button';
      tile.className = 'photo-tile';
      tile.setAttribute('data-span', filtered.length <= 2 ? '6' : item.span);
      tile.setAttribute('aria-pressed', isSelected ? 'true' : 'false');
      tile.setAttribute('aria-label', `${item.title} (${item.date})`);
      tile.innerHTML = `
        ${item.svg}
        <span class="tile-check" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor">
            <path d="M9,20.42L2.79,14.21L5.62,11.38L9,14.77L18.88,4.88L21.71,7.71L9,20.42Z" />
          </svg>
        </span>
        ${item.badge ? `<span class="tile-badge num">${item.badge}</span>` : ''}
        <span class="tile-caption">
          <span>${item.title}</span>
          ${state.offline ? '<span class="offline-tag">Ngoại tuyến</span>' : `<span class="num">${item.year}</span>`}
        </span>
      `;
      tile.addEventListener('click', () => {
        if (state.selected.has(item.id)) {
          state.selected.delete(item.id);
        } else {
          state.selected.add(item.id);
        }
        renderDemo();
      });
      wall.appendChild(tile);
    });
    stageContent.replaceChildren(wall);
  }

  function renderPeopleStage() {
    stageTitle.textContent = 'Mọi người · Nhận diện trên thiết bị';
    stageSub.textContent = 'Mô hình buffalo_l gom nhóm khuôn mặt hoàn toàn offline, đặt tên và gộp nhóm trong một chạm';
    const grid = document.createElement('div');
    grid.className = 'demo-panel-grid';
    DEMO_PEOPLE.forEach((person) => {
      const card = document.createElement('div');
      card.className = 'person-card';
      card.innerHTML = `
        <div class="person-avatar" aria-hidden="true">
          <svg viewBox="0 0 80 80" width="64" height="64">
            <rect width="80" height="80" fill="${person.bg}"/>
            <circle cx="40" cy="31" r="14" fill="${person.color}" opacity="0.85"/>
            <path d="M16 74 C16 54, 64 54, 64 74 Z" fill="${person.color}" opacity="0.72"/>
          </svg>
        </div>
        <div class="person-name">${person.name}</div>
        <div class="person-count num">${person.count}</div>
      `;
      grid.appendChild(card);
    });
    stageContent.replaceChildren(grid);
  }

  function renderCleanupStage() {
    stageTitle.textContent = 'Dọn dẹp · Ảnh trùng & Kiểm hỏng có Bản tốt';
    stageSub.textContent = 'Không bao giờ xoá thẳng khỏi đĩa — mọi mục chọn đều chuyển vào Thùng rác có hoàn tác';
    stageContent.innerHTML = `
      <div class="cleanup-demo-list num">
        <div class="cleanup-row">
          <div class="cleanup-files">
            <strong>Nhóm trùng BLAKE3 #14 · Tiết kiệm 14,8 MB</strong>
            <span class="mono" style="color:var(--fg-muted)">Giữ: D:\\Ảnh\\2025\\09\\IMG_4821.HEIC · Dư: D:\\Backup_Cu\\IMG_4821 (1).HEIC</span>
          </div>
          <span class="pill pill-primary">Đã chọn bản thừa</span>
        </div>
        <div class="cleanup-row">
          <div class="cleanup-files">
            <strong>Ảnh hỏng đã tìm thấy Bản tốt lành lặn</strong>
            <span class="mono" style="color:var(--fg-muted)">Hỏng: D:\\The_Nho_Cu\\DSC0912.JPG → Bản tốt: D:\\Ảnh\\2023\\04\\DSC0912.JPG</span>
          </div>
          <span class="pill pill-ok">Có bản tốt thay thế</span>
        </div>
        <div class="cleanup-row">
          <div class="cleanup-files">
            <strong>Ảnh iPhone có gain map MPF / Motion Photo</strong>
            <span class="mono" style="color:var(--fg-muted)">2.587 tệp từng bị công cụ cũ báo hỏng nhầm → Đã xác nhận giải mã tốt</span>
          </div>
          <span class="pill pill-ok">An toàn · Bỏ qua</span>
        </div>
      </div>
    `;
  }

  function renderPhoneStage() {
    stageTitle.textContent = 'Điện thoại · iPhone & Android';
    stageSub.textContent = 'Hỗ trợ song song cáp USB chỉ đọc và đồng bộ không dây qua ứng dụng Immich';
    stageContent.innerHTML = `
      <div class="phone-demo-split">
        <div class="phone-box">
          <span class="pill pill-primary">Qua cáp USB (WPD)</span>
          <h4>Chỉ đọc · Không xoá ảnh trên máy</h4>
          <p>Tự nhận diện iPhone và Android (Samsung, Pixel, Xiaomi, OPPO…), lọc bỏ thư mục rác <span class="mono">Android/data</span> và lập kế hoạch số ảnh mới trước khi chép.</p>
        </div>
        <div class="phone-box">
          <span class="pill pill-ok">Qua Wi-Fi · Cổng 2283</span>
          <h4>Nhúng sẵn máy chủ tương thích Immich</h4>
          <p>Mở app Immich trên điện thoại, nhập địa chỉ <span class="mono">http://10.5.10.37:2283</span> để tự động gửi ảnh, video 4K, Live Photo và Ảnh động về máy tính.</p>
        </div>
      </div>
    `;
  }

  function renderDemo() {
    if (!stageContent) return;
    document.querySelectorAll('[data-demo-view]').forEach((btn) => {
      const active = btn.getAttribute('data-demo-view') === state.view;
      btn.setAttribute('aria-current', active ? 'true' : 'false');
    });
    if (scrubber) {
      scrubber.style.display = state.view === 'photos' ? '' : 'none';
      scrubber.querySelectorAll('button[data-year]').forEach((b) => {
        const y = b.getAttribute('data-year');
        const active = state.year ? state.year === y : y === '2026';
        b.setAttribute('aria-current', active ? 'true' : 'false');
      });
    }
    if (searchClear) {
      searchClear.hidden = state.query.length === 0;
    }
    updateSelectionPill();
    updateDriveActivity();

    if (state.view === 'photos') renderPhotosStage();
    else if (state.view === 'people') renderPeopleStage();
    else if (state.view === 'cleanup') renderCleanupStage();
    else if (state.view === 'phone') renderPhoneStage();
  }

  document.querySelectorAll('[data-demo-view]').forEach((btn) => {
    btn.addEventListener('click', () => {
      state.view = btn.getAttribute('data-demo-view') || 'photos';
      renderDemo();
    });
  });

  document.querySelectorAll('.chip[data-query]').forEach((chip) => {
    chip.addEventListener('click', () => {
      const q = chip.getAttribute('data-query') || '';
      state.view = 'photos';
      state.year = '';
      state.query = q;
      if (searchInput) searchInput.value = q;
      document.querySelectorAll('.chip[data-query]').forEach((c) => {
        c.setAttribute('aria-pressed', c === chip ? 'true' : 'false');
      });
      renderDemo();
    });
  });

  if (searchInput) {
    searchInput.addEventListener('input', () => {
      state.view = 'photos';
      state.year = '';
      state.query = searchInput.value;
      document.querySelectorAll('.chip[data-query]').forEach((c) => {
        const match = (c.getAttribute('data-query') || '') === state.query.trim();
        c.setAttribute('aria-pressed', match ? 'true' : 'false');
      });
      renderDemo();
    });
  }

  if (searchClear) {
    searchClear.addEventListener('click', () => {
      state.query = '';
      if (searchInput) {
        searchInput.value = '';
        searchInput.focus();
      }
      document.querySelectorAll('.chip[data-query]').forEach((c) => {
        c.setAttribute('aria-pressed', c.getAttribute('data-query') === '' ? 'true' : 'false');
      });
      renderDemo();
    });
  }

  if (scrubber) {
    scrubber.querySelectorAll('button[data-year]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const y = btn.getAttribute('data-year') || '';
        state.view = 'photos';
        state.query = '';
        if (searchInput) searchInput.value = '';
        state.year = state.year === y ? '' : y;
        document.querySelectorAll('.chip[data-query]').forEach((c) => {
          c.setAttribute('aria-pressed', c.getAttribute('data-query') === '' && !state.year ? 'true' : 'false');
        });
        renderDemo();
      });
    });
  }

  if (driveToggle) {
    driveToggle.addEventListener('click', () => {
      state.offline = !state.offline;
      driveToggle.setAttribute('aria-pressed', state.offline ? 'true' : 'false');
      renderDemo();
    });
  }

  /* Section 2 Feature Tabs (accessible WAI-ARIA tabs with keyboard arrows) */
  const featureTabs = Array.from(document.querySelectorAll('.feature-tab[role="tab"]'));
  function activateFeatureTab(tab, focusTab = false) {
    featureTabs.forEach((t) => {
      const selected = t === tab;
      t.setAttribute('aria-selected', selected ? 'true' : 'false');
      t.tabIndex = selected ? 0 : -1;
      const panelId = t.getAttribute('aria-controls');
      const panel = panelId ? document.getElementById(panelId) : null;
      if (panel) panel.hidden = !selected;
    });
    if (focusTab) tab.focus();
  }

  featureTabs.forEach((tab, idx) => {
    tab.tabIndex = idx === 0 ? 0 : -1;
    tab.addEventListener('click', () => activateFeatureTab(tab, false));
    tab.addEventListener('keydown', (e) => {
      if (e.key === 'ArrowDown' || e.key === 'ArrowRight') {
        e.preventDefault();
        activateFeatureTab(featureTabs[(idx + 1) % featureTabs.length], true);
      } else if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') {
        e.preventDefault();
        activateFeatureTab(featureTabs[(idx - 1 + featureTabs.length) % featureTabs.length], true);
      }
    });
  });

  renderDemo();
  hydrateReleaseMetadata();
})();
