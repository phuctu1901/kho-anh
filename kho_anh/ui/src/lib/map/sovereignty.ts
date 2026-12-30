// Vietnamese sovereignty labels for Biển Đông, Quần đảo Hoàng Sa, and Quần đảo Trường Sa.
// Drawn on a dedicated non-interactive Leaflet pane below photo markers so Vietnamese names
// are always unambiguous at every zoom level without interfering with photo clicks.

import type * as L from 'leaflet';

interface SovereigntyLabel {
  lat: number;
  lon: number;
  title: string;
  subtitle?: string;
  kind: 'sea' | 'archipelago' | 'island';
  minZoom: number;
  maxZoom: number;
}

const SOVEREIGNTY_LABELS: readonly SovereigntyLabel[] = [
  {
    lat: 15.5,
    lon: 114.4,
    title: 'BIỂN ĐÔNG',
    kind: 'sea',
    minZoom: 4,
    maxZoom: 8,
  },
  {
    lat: 16.75,
    lon: 112.75,
    title: 'Quần đảo Hoàng Sa',
    subtitle: 'TP. Đà Nẵng · Việt Nam',
    kind: 'archipelago',
    minZoom: 4,
    maxZoom: 10,
  },
  {
    lat: 10.8,
    lon: 115.7,
    title: 'Quần đảo Trường Sa',
    subtitle: 'Tỉnh Khánh Hòa · Việt Nam',
    kind: 'archipelago',
    minZoom: 4,
    maxZoom: 10,
  },
  // Hoàng Sa islands (TP. Đà Nẵng, Việt Nam)
  { lat: 16.5345, lon: 111.6067, title: 'Đảo Hoàng Sa', kind: 'island', minZoom: 9, maxZoom: 19 },
  { lat: 16.8344, lon: 112.338, title: 'Đảo Phú Lâm', kind: 'island', minZoom: 9, maxZoom: 19 },
  { lat: 16.6683, lon: 112.7317, title: 'Đảo Linh Côn', kind: 'island', minZoom: 9, maxZoom: 19 },
  { lat: 15.7847, lon: 111.2039, title: 'Đảo Tri Tôn', kind: 'island', minZoom: 9, maxZoom: 19 },
  { lat: 16.4494, lon: 111.7061, title: 'Đảo Quang Hòa', kind: 'island', minZoom: 10, maxZoom: 19 },
  { lat: 16.4633, lon: 111.7417, title: 'Đảo Duy Mộng', kind: 'island', minZoom: 10, maxZoom: 19 },
  { lat: 16.0583, lon: 112.5417, title: 'Đảo Bạch Quy', kind: 'island', minZoom: 10, maxZoom: 19 },
  // Trường Sa islands (Tỉnh Khánh Hòa, Việt Nam)
  { lat: 8.6442, lon: 111.9197, title: 'Đảo Trường Sa', kind: 'island', minZoom: 8, maxZoom: 19 },
  { lat: 11.4292, lon: 114.3322, title: 'Đảo Song Tử Tây', kind: 'island', minZoom: 8, maxZoom: 19 },
  { lat: 9.8861, lon: 114.3303, title: 'Đảo Sinh Tồn', kind: 'island', minZoom: 8, maxZoom: 19 },
  { lat: 10.1789, lon: 114.3653, title: 'Đảo Nam Yết', kind: 'island', minZoom: 9, maxZoom: 19 },
  { lat: 10.3769, lon: 114.4789, title: 'Đảo Sơn Ca', kind: 'island', minZoom: 9, maxZoom: 19 },
  { lat: 8.9756, lon: 113.6989, title: 'Đảo Phan Vinh', kind: 'island', minZoom: 9, maxZoom: 19 },
  { lat: 8.9339, lon: 112.3492, title: 'Đảo Trường Sa Đông', kind: 'island', minZoom: 9, maxZoom: 19 },
  { lat: 7.8908, lon: 112.9211, title: 'Đảo An Bang', kind: 'island', minZoom: 9, maxZoom: 19 },
  { lat: 8.8556, lon: 112.2533, title: 'Đá Tây', kind: 'island', minZoom: 10, maxZoom: 19 },
  { lat: 8.6683, lon: 111.6683, title: 'Đá Lát', kind: 'island', minZoom: 10, maxZoom: 19 },
  { lat: 8.8533, lon: 114.6542, title: 'Đá Tiên Nữ', kind: 'island', minZoom: 10, maxZoom: 19 },
];

const STYLE_ID = 'kho-vn-sovereignty-style';

function ensureStyles(): void {
  if (typeof document === 'undefined' || document.getElementById(STYLE_ID)) return;
  const style = document.createElement('style');
  style.id = STYLE_ID;
  style.textContent = `
    .kho-vn-label {
      pointer-events: none !important;
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      text-align: center;
      white-space: nowrap;
      user-select: none;
      transform: translate(-50%, -50%);
    }
    .kho-vn-sea {
      padding: 3px 12px;
      border-radius: 8px;
      background: #6cd0ee;
      font-size: 11.5px;
      font-weight: 700;
      letter-spacing: 0.16em;
      color: #163a63;
    }
    .kho-vn-arch-box {
      padding: 3px 10px 4px;
      border-radius: 8px;
      background: rgba(108, 208, 238, 0.94);
      display: flex;
      flex-direction: column;
      align-items: center;
    }
    .kho-vn-arch-title {
      font-size: 12.5px;
      font-weight: 700;
      line-height: 1.22;
      color: #132c52;
      text-shadow: 0 0 5px rgba(255,255,255,0.85);
    }
    .kho-vn-arch-sub {
      margin-top: 1px;
      font-size: 10.5px;
      font-weight: 600;
      color: #1b3d6e;
      text-shadow: 0 0 4px rgba(255,255,255,0.8);
    }
    .kho-vn-island {
      display: inline-flex;
      align-items: center;
      gap: 4px;
      font-size: 11.5px;
      font-weight: 600;
      color: #17335e;
      text-shadow:
        -1px -1px 0 rgba(255,255,255,0.96),
         1px -1px 0 rgba(255,255,255,0.96),
        -1px  1px 0 rgba(255,255,255,0.96),
         1px  1px 0 rgba(255,255,255,0.96);
    }
    .kho-vn-dot {
      width: 5px;
      height: 5px;
      border-radius: 50%;
      background: #c62828;
      box-shadow: 0 0 0 1.5px #ffffff;
      flex-shrink: 0;
    }
    .dark .kho-vn-sea {
      background: #173a4c;
      color: #c8e0ff;
    }
    .dark .kho-vn-arch-box {
      background: rgba(23, 58, 76, 0.94);
    }
    .dark .kho-vn-arch-title {
      color: #dbeafe;
      text-shadow:
        -1px -1px 0 rgba(8,14,26,0.96),
         1px -1px 0 rgba(8,14,26,0.96),
        -1px  1px 0 rgba(8,14,26,0.96),
         1px  1px 0 rgba(8,14,26,0.96),
         0 0 6px rgba(8,14,26,0.95);
    }
    .dark .kho-vn-arch-sub {
      color: #accbfa;
      text-shadow:
        -1px -1px 0 rgba(8,14,26,0.95),
         1px -1px 0 rgba(8,14,26,0.95),
        -1px  1px 0 rgba(8,14,26,0.95),
         1px  1px 0 rgba(8,14,26,0.95);
    }
    .dark .kho-vn-island {
      color: #e2eeff;
      text-shadow:
        -1px -1px 0 rgba(8,14,26,0.96),
         1px -1px 0 rgba(8,14,26,0.96),
        -1px  1px 0 rgba(8,14,26,0.96),
         1px  1px 0 rgba(8,14,26,0.96);
    }
  `;
  document.head.appendChild(style);
}

function labelHtml(item: SovereigntyLabel): string {
  if (item.kind === 'sea') {
    return `<div class="kho-vn-label"><span class="kho-vn-sea">${item.title}</span></div>`;
  }
  if (item.kind === 'archipelago') {
    const sub = item.subtitle ? `<span class="kho-vn-arch-sub">${item.subtitle}</span>` : '';
    return `<div class="kho-vn-label"><div class="kho-vn-arch-box"><span class="kho-vn-arch-title">${item.title}</span>${sub}</div></div>`;
  }
  return `<div class="kho-vn-label"><span class="kho-vn-island"><span class="kho-vn-dot"></span><span>${item.title}</span></span></div>`;
}

export function attachVietnamSovereignty(LeafletMod: typeof L, map: L.Map): void {
  ensureStyles();
  const paneName = 'khoSovereigntyPane';
  if (!map.getPane(paneName)) {
    const pane = map.createPane(paneName);
    pane.style.zIndex = '350';
    pane.style.pointerEvents = 'none';
  }
  const group = LeafletMod.layerGroup();
  const entries = SOVEREIGNTY_LABELS.map((item) => {
    const icon = LeafletMod.divIcon({
      className: '',
      html: labelHtml(item),
      iconSize: [0, 0],
      iconAnchor: [0, 0],
    });
    const marker = LeafletMod.marker([item.lat, item.lon], {
      icon,
      interactive: false,
      keyboard: false,
      pane: paneName,
    });
    return { item, marker };
  });

  const syncZoom = () => {
    const z = map.getZoom();
    for (const { item, marker } of entries) {
      const visible = z >= item.minZoom && z <= item.maxZoom;
      if (visible && !group.hasLayer(marker)) {
        group.addLayer(marker);
      } else if (!visible && group.hasLayer(marker)) {
        group.removeLayer(marker);
      }
    }
  };

  group.addTo(map);
  syncZoom();
  map.on('zoomend', syncZoom);
}
