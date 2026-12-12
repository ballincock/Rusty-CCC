(function () {
  let renderer = null, scene = null, camera = null, animId = null;
  let interactiveParts = [];
  let cadGroup = null;
  let showDims = true;
  let allOpen = false;
  let orbit = { theta: 0.25, phi: 1.35, radius: 10.5, targetY: 3.6, dragging: false, lx: 0, ly: 0 };

  const COLOR_MAP = [
    ['frost', 0xf4f6f9], ['white', 0xf0f2f5], ['alabaster', 0xede6d6],
    ['linen', 0xe5dccb], ['fog', 0xb8bec7], ['grey', 0x8a929e],
    ['gray', 0x8a929e], ['slate', 0x4b5563], ['charcoal', 0x2d323b],
    ['black', 0x1e2128], ['navy', 0x1e3a5f], ['sage', 0x7d9282],
    ['oak', 0xb88b58], ['walnut', 0x5c3d28], ['maple', 0xd6b07c],
    ['cherry', 0x7a3326],
  ];

  function resolveThermofoilHex(name) {
    const low = String(name || '').toLowerCase();
    for (const [key, hex] of COLOR_MAP) {
      if (low.includes(key)) return hex;
    }
    return 0xd8dee9;
  }

  function buildMaterial(piece) {
    const baseHex = resolveThermofoilHex(piece.color);
    if (!piece.wood_grain) {
      return new THREE.MeshStandardMaterial({ color: baseHex, roughness: 0.36, metalness: 0.04 });
    }
    const c = document.createElement('canvas');
    c.width = 256;
    c.height = 256;
    const ctx = c.getContext('2d');
    const r = (baseHex >> 16) & 255, g = (baseHex >> 8) & 255, b = baseHex & 255;
    ctx.fillStyle = `rgb(${r},${g},${b})`;
    ctx.fillRect(0, 0, 256, 256);

    for (let i = 0; i < 160; i++) {
      const shade = (Math.random() - 0.5) * 34;
      ctx.fillStyle = `rgba(${Math.max(0, Math.min(255, r + shade))},${Math.max(0, Math.min(255, g + shade))},${Math.max(0, Math.min(255, b + shade))},0.35)`;
      if (piece.vertical_grain) {
        ctx.fillRect(Math.random() * 256, 0, 1 + Math.random() * 2.5, 256);
      } else {
        ctx.fillRect(0, Math.random() * 256, 256, 1 + Math.random() * 2.5);
      }
    }
    const tex = new THREE.CanvasTexture(c);
    tex.wrapS = THREE.RepeatWrapping;
    tex.wrapT = THREE.RepeatWrapping;
    return new THREE.MeshStandardMaterial({ map: tex, roughness: 0.52, metalness: 0.04 });
  }

  function makeCadLabelSprite(text, bg = 'rgba(15,23,42,0.88)', fg = '#7dd3fc') {
    const c = document.createElement('canvas');
    c.width = 360;
    c.height = 68;
    const ctx = c.getContext('2d');
    ctx.fillStyle = bg;
    ctx.beginPath();
    ctx.roundRect(4, 6, 352, 56, 10);
    ctx.fill();
    ctx.strokeStyle = fg;
    ctx.lineWidth = 2;
    ctx.stroke();
    ctx.fillStyle = fg;
    ctx.font = 'bold 24px monospace';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(text, 180, 35);
    const tex = new THREE.CanvasTexture(c);
    const mat = new THREE.SpriteMaterial({ map: tex, depthTest: false });
    const spr = new THREE.Sprite(mat);
    spr.scale.set(1.45, 0.28, 1);
    return spr;
  }

  function computePlateOffsetsIn(doorHIn) {
    const edge = doorHIn >= 24 ? 4.0 : 3.0;
    if (doorHIn <= 12) return [doorHIn / 2];
    if (doorHIn <= 48) return [edge, doorHIn - edge];
    if (doorHIn <= 72) return [edge, doorHIn / 2, doorHIn - edge];
    const span = doorHIn - 2 * edge;
    return [edge, edge + span / 3, edge + (2 * span) / 3, doorHIn - edge];
  }
  function buildFrontMesh(piece, wFt, hFt, mat) {
    const group = new THREE.Group();
    const depth = 0.0625;
    const profile = String(piece.door_profile || '').toLowerCase();

    if (piece.is_slab || piece.is_drawer || profile === 'slab') {
      const slab = new THREE.Mesh(new THREE.BoxGeometry(wFt, hFt, depth), mat);
      group.add(slab);
    } else if (profile === 'bevel' || profile === 'raised_panel') {
      const bevelW = Math.min(0.20, wFt * 0.24);
      const bevelH = Math.min(0.20, hFt * 0.24);
      const outer = new THREE.Mesh(new THREE.BoxGeometry(wFt, hFt, depth * 0.65), mat);
      const center = new THREE.Mesh(
        new THREE.BoxGeometry(Math.max(0.06, wFt - bevelW * 1.6), Math.max(0.06, hFt - bevelH * 1.6), depth * 0.45),
        mat
      );
      center.position.z = depth * 0.42;
      group.add(outer, center);
    } else {
      const stileW = Math.min(0.1875, wFt * 0.22);
      const railH = Math.min(0.1875, hFt * 0.22);
      const panel = new THREE.Mesh(
        new THREE.BoxGeometry(Math.max(0.05, wFt - stileW * 1.8), Math.max(0.05, hFt - railH * 1.8), depth * 0.42),
        mat
      );
      panel.position.z = -depth * 0.16;
      const leftStile = new THREE.Mesh(new THREE.BoxGeometry(stileW, hFt, depth), mat);
      leftStile.position.x = -wFt / 2 + stileW / 2;
      const rightStile = new THREE.Mesh(new THREE.BoxGeometry(stileW, hFt, depth), mat);
      rightStile.position.x = wFt / 2 - stileW / 2;
      const topRail = new THREE.Mesh(new THREE.BoxGeometry(wFt - stileW * 2, railH, depth), mat);
      topRail.position.y = hFt / 2 - railH / 2;
      const botRail = new THREE.Mesh(new THREE.BoxGeometry(wFt - stileW * 2, railH, depth), mat);
      botRail.position.y = -hFt / 2 + railH / 2;
      group.add(panel, leftStile, rightStile, topRail, botRail);
    }

    const hPos = String(piece.handle_position || '').toLowerCase();
    if (hPos && hPos !== 'none') {
      const pullMat = new THREE.MeshStandardMaterial({ color: 0xe2e8f0, metalness: 0.85, roughness: 0.22 });
      const isHoriz = piece.is_drawer || hPos.includes('top') || hPos.includes('bottom') || hPos.includes('center');
      const pullGeo = isHoriz
        ? new THREE.BoxGeometry(Math.min(0.42, wFt * 0.45), 0.028, 0.06)
        : new THREE.BoxGeometry(0.028, Math.min(0.42, hFt * 0.35), 0.06);
      const pull = new THREE.Mesh(pullGeo, pullMat);
      pull.position.z = depth * 0.5 + 0.032;

      if (piece.is_drawer || hPos.includes('center')) pull.position.set(0, 0, pull.position.z);
      else if (hPos.includes('top')) pull.position.set(0, hFt / 2 - 0.14, pull.position.z);
      else if (hPos.includes('bottom')) pull.position.set(0, -hFt / 2 + 0.14, pull.position.z);
      else if (hPos.includes('left')) pull.position.set(-wFt / 2 + 0.12, 0, pull.position.z);
      else pull.position.set(wFt / 2 - 0.12, 0, pull.position.z);
      group.add(pull);
    }
    return group;
  }

  function populateCarcassInterior(parentGroup, bayWFt, bayHFt, boxDepth, interiorType, plateHeightsAffIn, hingeLeft) {
    const shelfMat = new THREE.MeshStandardMaterial({ color: 0xd1d5db, roughness: 0.65 });
    const rodMat = new THREE.MeshStandardMaterial({ color: 0xe5e7eb, metalness: 0.9, roughness: 0.2 });
    const kind = String(interiorType || 'shelves').toLowerCase();

    if (kind === 'double_hang' || kind === 'long_hang') {
      const rodHeights = kind === 'double_hang' ? [bayHFt * 0.46, bayHFt * 0.88] : [bayHFt * 0.88];
      rodHeights.forEach((ry) => {
        const rod = new THREE.Mesh(new THREE.CylinderGeometry(0.045, 0.045, bayWFt - 0.12, 14), rodMat);
        rod.rotation.z = Math.PI / 2;
        rod.position.set(0, ry - bayHFt / 2, 0.05);
        parentGroup.add(rod);
      });
    } else {
      const count = Math.max(2, Math.floor(bayHFt / 1.15));
      for (let i = 1; i < count; i++) {
        const sh = new THREE.Mesh(new THREE.BoxGeometry(bayWFt - 0.12, 0.05, boxDepth - 0.14), shelfMat);
        sh.position.set(0, -bayHFt / 2 + (bayHFt / count) * i, -0.02);
        if (kind === 'shoe_shelves') sh.rotation.x = 0.24;
        parentGroup.add(sh);
      }
    }

    const plateMat = new THREE.MeshBasicMaterial({ color: 0x38bdf8 });
    const sideX = hingeLeft ? -bayWFt / 2 + 0.07 : bayWFt / 2 - 0.07;
    plateHeightsAffIn.forEach((affIn) => {
      const marker = new THREE.Mesh(new THREE.BoxGeometry(0.03, 0.14, 0.12), plateMat);
      marker.position.set(sideX, affIn / 12 - bayHFt / 2 - 0.33, boxDepth / 2 - 0.14);
      parentGroup.add(marker);
    });
  }
    function updateCamera() {
    if (!camera) return;
    const sinP = Math.sin(orbit.phi);
    camera.position.set(
      orbit.radius * sinP * Math.sin(orbit.theta),
      orbit.targetY + orbit.radius * Math.cos(orbit.phi),
      orbit.radius * sinP * Math.cos(orbit.theta)
    );
    camera.lookAt(0, orbit.targetY, 0);
  }

  window.openCloset3D = function (job) {
    if (!job || !window.THREE) {
      if (typeof showToast === 'function') showToast('Three.js viewer unavailable.');
      return;
    }
    const modal = document.getElementById('closet3d-modal');
    const wrap = document.getElementById('closet3d-canvas-wrap');
    const title = document.getElementById('closet3d-title');
    const footer = document.getElementById('closet3d-footer');
    modal.classList.remove('hidden');
    wrap.innerHTML = '';
    interactiveParts = [];
    allOpen = false;

    const ceilIn = Number(job.ceiling_height_in) > 0 ? Number(job.ceiling_height_in) : 96;
    title.textContent = `🧊 3D Closet & Room CAD Preview — #${job.job_number} (${job.job_name})`;

    const w = wrap.clientWidth || 940;
    const h = wrap.clientHeight || 540;
    scene = new THREE.Scene();
    scene.background = new THREE.Color(0x0d111a);
    cadGroup = new THREE.Group();
    cadGroup.visible = showDims;
    scene.add(cadGroup);

    camera = new THREE.PerspectiveCamera(42, w / h, 0.1, 120);
    renderer = new THREE.WebGLRenderer({ antialias: true });
    renderer.setSize(w, h);
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    wrap.appendChild(renderer.domElement);

    scene.add(new THREE.AmbientLight(0xffffff, 0.75));
    const keyLight = new THREE.DirectionalLight(0xfff7ed, 0.95);
    keyLight.position.set(7, 12, 10);
    scene.add(keyLight);

    const units = [];
    (job.pieces || []).forEach((p) => {
      const qty = Math.min(Math.max(1, Number(p.quantity) || 1), 40);
      for (let i = 0; i < qty; i++) units.push(p);
    });

    const explicitMap = new Map();
    const autoUnits = [];
    units.forEach((u) => {
      const bIdx = Number(u.bay_index) || 0;
      const wIdx = Number(u.wall_index) || 0;
      if (bIdx > 0) {
        const key = `${wIdx}:${bIdx}`;
        if (!explicitMap.has(key)) explicitMap.set(key, { wallIdx: wIdx, bayIdx: bIdx, items: [], widthIn: 0, heightIn: 0 });
        const b = explicitMap.get(key);
        b.items.push(u);
        b.widthIn = Math.max(b.widthIn, Number(u.width) || 18);
        b.heightIn += (Number(u.height) || 30) + 0.5;
      } else {
        autoUnits.push(u);
      }
    });

    const bays = Array.from(explicitMap.values()).sort((a, b) => a.wallIdx - b.wallIdx || a.bayIdx - b.bayIdx);
    let curBay = { wallIdx: 0, bayIdx: bays.length + 1, items: [], widthIn: 0, heightIn: 0 };
    autoUnits.forEach((u) => {
      const uW = Number(u.width) || 18, uH = Number(u.height) || 30;
      if (curBay.items.length > 0 && (curBay.heightIn + uH > 86 || Math.abs(curBay.widthIn - uW) > 8)) {
        bays.push(curBay);
        curBay = { wallIdx: 0, bayIdx: bays.length + 1, items: [], widthIn: 0, heightIn: 0 };
      }
      curBay.items.push(u);
      curBay.widthIn = Math.max(curBay.widthIn, uW);
      curBay.heightIn += uH + 0.5;
    });
    if (curBay.items.length > 0) bays.push(curBay);

    const backBays = bays.filter((b) => b.wallIdx === 0);
    const totalRunIn = backBays.reduce((acc, b) => acc + b.widthIn + 0.75, 0.75);
    const roomWIn = Math.max(Number(job.room_width_in) || 0, totalRunIn + 24);
    const roomDIn = Math.max(Number(job.room_depth_in) || 0, 72);
    const wallWFt = roomWIn / 12, wallDFt = roomDIn / 12, ceilFt = ceilIn / 12;
    const boxDepth = 1.58;

    const floor = new THREE.Mesh(
      new THREE.PlaneGeometry(wallWFt + 4, wallDFt + 4),
      new THREE.MeshStandardMaterial({ color: 0x181c26, roughness: 0.85 })
    );
    floor.rotation.x = -Math.PI / 2;
    scene.add(floor);

    const wallMat = new THREE.MeshStandardMaterial({ color: 0x232936, roughness: 0.9 });
    const backWall = new THREE.Mesh(new THREE.BoxGeometry(wallWFt, ceilFt, 0.2), wallMat);
    backWall.position.set(0, ceilFt / 2, -wallDFt / 2);
    scene.add(backWall);

    if (bays.some((b) => b.wallIdx === 1)) {
      const leftWall = new THREE.Mesh(new THREE.BoxGeometry(0.2, ceilFt, wallDFt), wallMat);
      leftWall.position.set(-wallWFt / 2, ceilFt / 2, 0);
      scene.add(leftWall);
    }
    if (bays.some((b) => b.wallIdx === 2)) {
      const rightWall = new THREE.Mesh(new THREE.BoxGeometry(0.2, ceilFt, wallDFt), wallMat);
      rightWall.position.set(wallWFt / 2, ceilFt / 2, 0);
      scene.add(rightWall);
    }
    const carcassMat = new THREE.MeshStandardMaterial({ color: 0x333a4b, roughness: 0.72 });
    const toeMat = new THREE.MeshStandardMaterial({ color: 0x11141c, roughness: 0.85 });
    const crownMat = new THREE.MeshStandardMaterial({ color: 0x475569, roughness: 0.5 });
    const topMat = new THREE.MeshStandardMaterial({ color: 0xd6cfc2, roughness: 0.32, metalness: 0.06 });
    const allPlateNotes = [];

    function renderBaySection(wallGroup, bay, localX, wallDepthFt, isFirstBay) {
      const bayWFt = bay.widthIn / 12;
      const lowerItems = [], upperItems = [], counterItems = [];

      bay.items.forEach((p) => {
        const z = String(p.zone || 'auto').toLowerCase();
        const aff = Number(p.elevation_aff_in) || 0;
        const ptype = String(p.part_type || '').toLowerCase();
        if (z === 'countertop' || ptype.includes('counter') || ptype.includes('bench')) {
          counterItems.push(p);
        } else if (z === 'upper' || z === 'bridge' || (z === 'auto' && aff >= 48)) {
          upperItems.push(p);
        } else {
          lowerItems.push(p);
        }
      });

      const hasBaseOnly = lowerItems.some((p) => String(p.zone || '').toLowerCase() === 'base');
      const needsCounter = counterItems.length > 0 || hasBaseOnly;
      let bayHingeLeft = true;

      if (lowerItems.length > 0) {
        const lowerSumIn = lowerItems.reduce((s, p) => s + (Number(p.height) || 24) + 0.25, 0);
        const lowerHFt = Math.max(2.4, Math.min(ceilFt - 0.35, lowerSumIn / 12));
        const centerZ = -wallDepthFt / 2 + boxDepth / 2 + 0.1;

        const toe = new THREE.Mesh(new THREE.BoxGeometry(bayWFt, 0.333, boxDepth - 0.25), toeMat);
        toe.position.set(localX + bayWFt / 2, 0.166, centerZ - 0.125);
        wallGroup.add(toe);

        const box = new THREE.Group();
        box.position.set(localX + bayWFt / 2, lowerHFt / 2 + 0.333, centerZ);
        const backP = new THREE.Mesh(new THREE.BoxGeometry(bayWFt, lowerHFt, 0.04), carcassMat);
        backP.position.z = -boxDepth / 2 + 0.02;
        const leftP = new THREE.Mesh(new THREE.BoxGeometry(0.0625, lowerHFt, boxDepth), carcassMat);
        leftP.position.x = -bayWFt / 2 + 0.03125;
        const rightP = new THREE.Mesh(new THREE.BoxGeometry(0.0625, lowerHFt, boxDepth), carcassMat);
        rightP.position.x = bayWFt / 2 - 0.03125;
        const topP = new THREE.Mesh(new THREE.BoxGeometry(bayWFt, 0.0625, boxDepth), carcassMat);
        topP.position.y = lowerHFt / 2 - 0.03125;
        const botP = new THREE.Mesh(new THREE.BoxGeometry(bayWFt, 0.0625, boxDepth), carcassMat);
        botP.position.y = -lowerHFt / 2 + 0.03125;
        box.add(backP, leftP, rightP, topP, botP);

        if (!needsCounter && upperItems.length === 0) {
          const crown = new THREE.Mesh(new THREE.BoxGeometry(bayWFt + 0.04, 0.25, boxDepth + 0.08), crownMat);
          crown.position.set(0, lowerHFt / 2 + 0.125, 0.04);
          box.add(crown);
        }
        wallGroup.add(box);

        let curYIn = 4.0;
        const plates = [];
        lowerItems.forEach((p) => {
          const isHalf = String(p.overlay_type || '').toLowerCase().includes('half');
          const wIn = Math.max(4, (Number(p.width) || 18) - (isHalf ? 0.5 : 0.125));
          const hIn = Number(p.height) || 24;
          const affIn = Number(p.elevation_aff_in) > 0 ? Number(p.elevation_aff_in) : curYIn;
          const wFt = wIn / 12, hFt = hIn / 12;
          const front = buildFrontMesh(p, wFt, hFt, buildMaterial(p));
          const pivot = new THREE.Group();
          const hSide = String(p.hinge_side || '').toLowerCase();
          const hPos = String(p.handle_position || '').toLowerCase();
          const hingeLeft = hSide ? hSide !== 'right' : !hPos.includes('left');
          bayHingeLeft = hingeLeft;
          const frontZ = centerZ + boxDepth / 2 + 0.035;

          if (p.is_drawer || p.is_hamper) {
            pivot.position.set(localX + bayWFt / 2, (affIn + hIn / 2) / 12, frontZ);
            pivot.add(front);
            pivot.userData = { kind: p.is_hamper ? 'hamper' : 'drawer', open: false, progress: 0, baseZ: frontZ };
          } else {
            const hingeX = hingeLeft ? localX + (bayWFt - wFt) / 2 : localX + (bayWFt + wFt) / 2;
            pivot.position.set(hingeX, (affIn + hIn / 2) / 12, frontZ);
            front.position.x = hingeLeft ? wFt / 2 : -wFt / 2;
            pivot.add(front);
            pivot.userData = { kind: 'door', hingeLeft, open: false, progress: 0, baseZ: frontZ };
            const pAff = computePlateOffsetsIn(hIn).map((o) => Math.round((affIn + o) * 10) / 10);
            plates.push(...pAff);
            allPlateNotes.push(`Bay ${bay.bayIdx} (${wIn}"×${hIn}"): ${pAff.join('", ')}" AFF`);
          }
          wallGroup.add(pivot);
          interactiveParts.push(pivot);
          curYIn = affIn + hIn + 0.25;
        });

        const intType = lowerItems.find((x) => x.interior_type)?.interior_type || 'shelves';
        populateCarcassInterior(box, bayWFt, lowerHFt, boxDepth, intType, plates, bayHingeLeft);

        if (needsCounter) {
          const ctMat = counterItems[0] ? buildMaterial(counterItems[0]) : topMat;
          const ctMesh = new THREE.Mesh(new THREE.BoxGeometry(bayWFt + 0.04, 0.125, boxDepth + 0.12), ctMat);
          ctMesh.position.set(localX + bayWFt / 2, lowerHFt + 0.333 + 0.0625, centerZ + 0.05);
          wallGroup.add(ctMesh);
        }
      }
            if (upperItems.length > 0) {
        const upperDepth = 1.08;
        const upSumIn = upperItems.reduce((s, p) => s + (Number(p.height) || 30) + 0.25, 0);
        const upHFt = Math.max(1.2, Math.min(3.4, upSumIn / 12));
        const firstAff = Number(upperItems[0].elevation_aff_in) || 0;
        const baseAffIn = firstAff >= 48 ? firstAff : 54.0;
        const upCenterZ = -wallDepthFt / 2 + upperDepth / 2 + 0.1;

        const upBox = new THREE.Group();
        upBox.position.set(localX + bayWFt / 2, baseAffIn / 12 + upHFt / 2, upCenterZ);
        const uBack = new THREE.Mesh(new THREE.BoxGeometry(bayWFt, upHFt, 0.04), carcassMat);
        uBack.position.z = -upperDepth / 2 + 0.02;
        const uLeft = new THREE.Mesh(new THREE.BoxGeometry(0.0625, upHFt, upperDepth), carcassMat);
        uLeft.position.x = -bayWFt / 2 + 0.03125;
        const uRight = new THREE.Mesh(new THREE.BoxGeometry(0.0625, upHFt, upperDepth), carcassMat);
        uRight.position.x = bayWFt / 2 - 0.03125;
        const uTop = new THREE.Mesh(new THREE.BoxGeometry(bayWFt, 0.0625, upperDepth), carcassMat);
        uTop.position.y = upHFt / 2 - 0.03125;
        const uBot = new THREE.Mesh(new THREE.BoxGeometry(bayWFt, 0.0625, upperDepth), carcassMat);
        uBot.position.y = -upHFt / 2 + 0.03125;
        const uCrown = new THREE.Mesh(new THREE.BoxGeometry(bayWFt + 0.04, 0.22, upperDepth + 0.08), crownMat);
        uCrown.position.set(0, upHFt / 2 + 0.11, 0.04);
        upBox.add(uBack, uLeft, uRight, uTop, uBot, uCrown);
        wallGroup.add(upBox);

        let upCurIn = baseAffIn;
        const upPlates = [];
        upperItems.forEach((p) => {
          const isHalf = String(p.overlay_type || '').toLowerCase().includes('half');
          const wIn = Math.max(4, (Number(p.width) || 18) - (isHalf ? 0.5 : 0.125));
          const hIn = Number(p.height) || 30;
          const affIn = Number(p.elevation_aff_in) >= 48 ? Number(p.elevation_aff_in) : upCurIn;
          const wFt = wIn / 12, hFt = hIn / 12;
          const front = buildFrontMesh(p, wFt, hFt, buildMaterial(p));
          const pivot = new THREE.Group();
          const hSide = String(p.hinge_side || '').toLowerCase();
          const hingeLeft = hSide !== 'right';
          bayHingeLeft = hingeLeft;
          const frontZ = upCenterZ + upperDepth / 2 + 0.035;
          const hingeX = hingeLeft ? localX + (bayWFt - wFt) / 2 : localX + (bayWFt + wFt) / 2;

          pivot.position.set(hingeX, (affIn + hIn / 2) / 12, frontZ);
          front.position.x = hingeLeft ? wFt / 2 : -wFt / 2;
          pivot.add(front);
          pivot.userData = { kind: 'door', hingeLeft, open: false, progress: 0, baseZ: frontZ };
          wallGroup.add(pivot);
          interactiveParts.push(pivot);

          const pAff = computePlateOffsetsIn(hIn).map((o) => Math.round((affIn + o) * 10) / 10);
          upPlates.push(...pAff);
          allPlateNotes.push(`Upper Bay ${bay.bayIdx}: ${pAff.join('", ')}" AFF`);
          upCurIn = affIn + hIn + 0.25;
        });
        populateCarcassInterior(upBox, bayWFt, upHFt, upperDepth, 'shelves', upPlates, bayHingeLeft);
      }

      if (isFirstBay) {
        const dimLbl = makeCadLabelSprite(`Bay ${bay.bayIdx}: ${bay.widthIn}" W`);
        dimLbl.position.set(localX + bayWFt / 2, ceilFt - 0.85, -wallDepthFt / 2 + boxDepth);
        cadGroup.add(dimLbl);
      }
    }

    [0, 1, 2].forEach((wIdx) => {
      const wBays = bays.filter((b) => b.wallIdx === wIdx);
      if (!wBays.length) return;
      const runIn = wBays.reduce((acc, b) => acc + b.widthIn + 0.75, 0.75);
      const wGroup = new THREE.Group();
      const depthSpan = wIdx === 0 ? wallDFt : wallWFt;

      if (wIdx === 1) {
        wGroup.rotation.y = Math.PI / 2;
        wGroup.position.set(0, 0, 0.85);
      } else if (wIdx === 2) {
        wGroup.rotation.y = -Math.PI / 2;
        wGroup.position.set(0, 0, 0.85);
      }

      let curX = -(runIn / 12) / 2 + 0.06;
      wBays.forEach((b) => {
        renderBaySection(wGroup, b, curX, depthSpan, wIdx === 0);
        curX += b.widthIn / 12 + 0.0625;
      });
      scene.add(wGroup);
    });
        const runLbl = makeCadLabelSprite(`TOTAL RUN: ${totalRunIn.toFixed(1)}" W • CEIL: ${ceilIn}"`, 'rgba(17,24,39,0.92)', '#fcd34d');
    runLbl.scale.set(2.4, 0.36, 1);
    runLbl.position.set(0, ceilFt - 0.35, -wallDFt / 2 + boxDepth + 0.2);
    cadGroup.add(runLbl);

    orbit.targetY = ceilFt * 0.45;
    orbit.radius = Math.max(8.5, (totalRunIn / 12) * 1.25);
    updateCamera();

    const dom = renderer.domElement;
    const raycaster = new THREE.Raycaster();
    const pointer = new THREE.Vector2();
    let downX = 0, downY = 0;

    dom.onpointerdown = (e) => { orbit.dragging = true; orbit.lx = downX = e.clientX; orbit.ly = downY = e.clientY; };
    dom.onpointermove = (e) => {
      if (!orbit.dragging) return;
      orbit.theta -= (e.clientX - orbit.lx) * 0.008;
      orbit.phi = Math.max(0.35, Math.min(1.52, orbit.phi - (e.clientY - orbit.ly) * 0.008));
      orbit.lx = e.clientX;
      orbit.ly = e.clientY;
      updateCamera();
    };
    dom.onpointerup = (e) => {
      orbit.dragging = false;
      if (Math.hypot(e.clientX - downX, e.clientY - downY) < 6) {
        const rect = dom.getBoundingClientRect();
        pointer.x = ((e.clientX - rect.left) / rect.width) * 2 - 1;
        pointer.y = -((e.clientY - rect.top) / rect.height) * 2 + 1;
        raycaster.setFromCamera(pointer, camera);
        const hits = raycaster.intersectObjects(interactiveParts, true);
        if (hits.length > 0) {
          let obj = hits[0].object;
          while (obj && !obj.userData.kind) obj = obj.parent;
          if (obj) obj.userData.open = !obj.userData.open;
        }
      }
    };
    dom.onwheel = (e) => {
      e.preventDefault();
      orbit.radius = Math.max(3.5, Math.min(26, orbit.radius + e.deltaY * 0.006));
      updateCamera();
    };

    const plateSummary = allPlateNotes.slice(0, 3).join('  |  ') || 'No hinged doors';
    footer.innerHTML = `<span>Run: <strong>${totalRunIn.toFixed(1)}" W</strong> • Bays: <strong>${bays.length}</strong></span><span style="color:#7dd3fc;">32mm Hinge Plates: <strong>${plateSummary}</strong></span>`;

    function animate() {
      animId = requestAnimationFrame(animate);
      interactiveParts.forEach((p) => {
        const target = p.userData.open ? 1 : 0;
        p.userData.progress += (target - p.userData.progress) * 0.14;
        const t = p.userData.progress;
        if (p.userData.kind === 'drawer') {
          p.position.z = p.userData.baseZ + t * 0.85;
        } else if (p.userData.kind === 'hamper') {
          p.rotation.x = t * 0.45;
        } else {
          const dir = p.userData.hingeLeft ? -1 : 1;
          p.rotation.y = dir * t * 1.4;
        }
      });
      renderer.render(scene, camera);
    }
    animate();
  };

  window.toggleCloset3DDims = function () {
    showDims = !showDims;
    if (cadGroup) cadGroup.visible = showDims;
  };
  window.snapCloset3DElevation = function () {
    orbit.theta = 0;
    orbit.phi = Math.PI / 2;
    updateCamera();
  };
  window.resetCloset3DCamera = function () {
    orbit.theta = 0.25;
    orbit.phi = 1.35;
    updateCamera();
  };
  window.toggleAllCloset3DOpen = function () {
    allOpen = !allOpen;
    interactiveParts.forEach((p) => { p.userData.open = allOpen; });
  };
  window.closeCloset3D = function () {
    if (animId) cancelAnimationFrame(animId);
    animId = null;
    if (renderer) { renderer.dispose(); renderer = null; }
    document.getElementById('closet3d-modal')?.classList.add('hidden');
  };
})();
