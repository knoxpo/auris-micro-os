import * as THREE from 'three';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';

/*
 * The processor on the home page: the parts of an ESP32 that Auris works with, on a board with
 * its flash. It shows how the parts work together, and is not a true picture of the silicon.
 *
 * It is not the logo. The brand guide does not allow the glyph to be turned or made 3D.
 */

export type BlockId =
  | 'core0'
  | 'core1'
  | 'ram'
  | 'rom'
  | 'timer'
  | 'interrupts'
  | 'serial'
  | 'rtc'
  | 'radio'
  | 'boot'
  | 'slotA'
  | 'slotB'
  | 'records';

export interface Scene {
  /** Blocks that light up, and the ways that data takes between them. */
  show(active: BlockId[], flows: Array<[BlockId, BlockId]>): void;
  colour(accent: string, dark: boolean): void;
  dispose(): void;
}

interface Place {
  x: number;
  z: number;
  width: number;
  depth: number;
  height: number;
  /** Bottom of the block. */
  y: number;
}

interface Block {
  mesh: THREE.Mesh;
  material: THREE.MeshStandardMaterial;
  light: THREE.Sprite;
  /** How much it is lit now, and how much it should be. */
  level: number;
  wanted: number;
}

const DIE = 0.34;
const FLASH = 0.42;
const places: Record<BlockId, Place> = {
  core0: { x: -0.72, z: -0.78, width: 1.32, depth: 1.2, height: 0.3, y: DIE },
  core1: { x: 0.72, z: -0.78, width: 1.32, depth: 1.2, height: 0.2, y: DIE },
  ram: { x: -0.36, z: 0.32, width: 2.04, depth: 0.8, height: 0.18, y: DIE },
  rom: { x: 1.04, z: 0.32, width: 0.68, depth: 0.8, height: 0.18, y: DIE },
  timer: { x: -1.16, z: 1.1, width: 0.46, depth: 0.52, height: 0.22, y: DIE },
  interrupts: { x: -0.58, z: 1.1, width: 0.5, depth: 0.52, height: 0.22, y: DIE },
  serial: { x: 0.01, z: 1.1, width: 0.46, depth: 0.52, height: 0.22, y: DIE },
  rtc: { x: 0.58, z: 1.1, width: 0.46, depth: 0.52, height: 0.22, y: DIE },
  radio: { x: 1.15, z: 1.1, width: 0.46, depth: 0.52, height: 0.16, y: DIE },
  boot: { x: 3.93, z: -0.82, width: 1.1, depth: 0.22, height: 0.12, y: FLASH },
  slotA: { x: 3.93, z: -0.3, width: 1.1, depth: 0.66, height: 0.12, y: FLASH },
  slotB: { x: 3.93, z: 0.46, width: 1.1, depth: 0.66, height: 0.12, y: FLASH },
  records: { x: 3.93, z: 1.0, width: 1.1, depth: 0.22, height: 0.12, y: FLASH },
};
const ids = Object.keys(places) as BlockId[];

/** A square with round corners around the middle, as a shape or as a hole. */
function roundedSquare(half: number, radius: number, path = new THREE.Shape()) {
  path.moveTo(-half + radius, -half);
  path.lineTo(half - radius, -half);
  path.absarc(half - radius, -half + radius, radius, -Math.PI / 2, 0, false);
  path.lineTo(half, half - radius);
  path.absarc(half - radius, half - radius, radius, 0, Math.PI / 2, false);
  path.lineTo(-half + radius, half);
  path.absarc(-half + radius, half - radius, radius, Math.PI / 2, Math.PI, false);
  path.lineTo(-half, -half + radius);
  path.absarc(-half + radius, -half + radius, radius, Math.PI, Math.PI * 1.5, false);
  return path;
}

function ringGeometry(inner: number, width: number) {
  const shape = roundedSquare(inner + width, 0.42 + (inner + width - 1.6) * 0.75);
  shape.holes.push(roundedSquare(inner, 0.42 + (inner - 1.6) * 0.75) as THREE.Path);
  const geometry = new THREE.ExtrudeGeometry(shape, {
    depth: 0.16,
    bevelEnabled: true,
    bevelThickness: 0.035,
    bevelSize: 0.03,
    bevelSegments: 4,
    curveSegments: 20,
  });
  geometry.rotateX(-Math.PI / 2);
  return geometry;
}

const fluxVertex = /* glsl */ `
  varying vec2 place;
  void main() {
    place = uv;
    gl_Position = vec4(position.xy, 1.0, 1.0);
  }
`;
/* Slow ribbons of light behind the processor. The pointer pushes them aside, and fine grain keeps
   the gradients from showing bands. */
const fluxFragment = /* glsl */ `
  precision highp float;
  varying vec2 place;
  uniform float time, ratio, strength;
  uniform vec2 pointer, push;
  uniform vec3 accent;

  float hash(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
  }
  float noise(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x),
               mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
  }
  float layers(vec2 p) {
    float sum = 0.0, size = 0.5;
    for (int i = 0; i < 4; i++) {
      sum += size * noise(p);
      p = p * 2.03 + 17.1;
      size *= 0.5;
    }
    return sum;
  }
  void main() {
    vec2 p = vec2(place.x * ratio, place.y);
    vec2 away = p - vec2(pointer.x * ratio, pointer.y);
    float near = exp(-dot(away, away) * 9.0);
    p -= push * near * 0.55;
    p += vec2(-away.y, away.x) * near * 0.35;

    float bend = layers(p * 0.85 + vec2(time * 0.03, -time * 0.018)) - 0.47;
    float light = near * 0.1;
    for (int i = 0; i < 3; i++) {
      float n = float(i);
      float middle = 0.16 + n * 0.31 + bend * (0.95 - n * 0.2)
        + 0.10 * sin(p.x * (1.5 + n * 0.4) + time * (0.11 + n * 0.03) + n * 2.1);
      float gap = p.y - middle;
      // Falls off slowly below the ribbon and fast above it, like light on an edge.
      float edge = gap > 0.0 ? exp(-gap * gap * 900.0) : exp(gap * (7.0 + n * 3.0));
      float along = smoothstep(0.32, 0.72, noise(vec2(p.x * 1.25 - time * 0.05 + n * 7.3, n * 3.1)));
      light += edge * along * (0.62 - n * 0.16);
    }
    light *= smoothstep(0.0, 0.2, place.y) * strength;
    light += (hash(place * 913.0 + fract(time)) - 0.5) * 0.028 * step(0.004, light);
    light = clamp(light, 0.0, 1.0);
    gl_FragColor = vec4(accent * light, light);
  }
`;

/** Hex colour as the three numbers that go to the screen unchanged. */
const plain = (hex: string) => {
  const value = Number.parseInt(hex.slice(1), 16);
  return new THREE.Vector3((value >> 16) / 255, ((value >> 8) & 255) / 255, (value & 255) / 255);
};

function glowTexture() {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 128;
  const context = canvas.getContext('2d');
  if (context) {
    const gradient = context.createRadialGradient(64, 64, 0, 64, 64, 64);
    gradient.addColorStop(0, 'rgba(255,255,255,1)');
    gradient.addColorStop(0.35, 'rgba(255,255,255,0.35)');
    gradient.addColorStop(1, 'rgba(255,255,255,0)');
    context.fillStyle = gradient;
    context.fillRect(0, 0, 128, 128);
  }
  return new THREE.CanvasTexture(canvas);
}

/**
 * Draws on `canvas` until `dispose`. If `gap` has a height, the processor goes there, and
 * otherwise to the right half. `labels` are elements that follow their block while it is lit.
 * With `still`, nothing moves by itself: it only draws when something changes.
 * Throws if the browser has no WebGL.
 */
export function createProcessor(
  canvas: HTMLCanvasElement,
  gap: HTMLElement,
  labels: ReadonlyMap<BlockId, HTMLElement>,
  still: boolean,
): Scene {
  const renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true });
  renderer.setPixelRatio(Math.min(devicePixelRatio, 1.75));
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.autoClear = false;

  const scene = new THREE.Scene();
  const generator = new THREE.PMREMGenerator(renderer);
  const room = new RoomEnvironment();
  const environment = generator.fromScene(room, 0.03);
  scene.environment = environment.texture;
  room.dispose();
  generator.dispose();

  const camera = new THREE.PerspectiveCamera(26, 1, 1, 400);
  const model = new THREE.Group();
  scene.add(model);
  const accent = new THREE.Color('#7475d6');

  // ---- the flux behind everything
  const flux = new THREE.ShaderMaterial({
    vertexShader: fluxVertex,
    fragmentShader: fluxFragment,
    uniforms: {
      time: { value: 20 },
      ratio: { value: 1 },
      strength: { value: 0.6 },
      pointer: { value: new THREE.Vector2(0.7, 0.5) },
      push: { value: new THREE.Vector2() },
      accent: { value: new THREE.Vector3() },
    },
    transparent: true,
    premultipliedAlpha: true,
    blending: THREE.NoBlending,
    depthTest: false,
    depthWrite: false,
  });
  const backdrop = new THREE.Scene();
  const sheet = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), flux);
  sheet.frustumCulled = false;
  backdrop.add(sheet);

  // ---- the board
  const board = new THREE.MeshStandardMaterial({ metalness: 0.25, roughness: 0.62 });
  const gold = new THREE.MeshStandardMaterial({ color: '#c9a45c', metalness: 1, roughness: 0.32 });
  const metal = new THREE.MeshStandardMaterial({
    metalness: 1,
    roughness: 0.13,
    envMap: environment.texture,
  });
  const base = new THREE.MeshStandardMaterial({ metalness: 0.5, roughness: 0.45 });
  const trace = new THREE.MeshStandardMaterial({ metalness: 0.7, roughness: 0.4 });

  const slab = new THREE.Mesh(new RoundedBoxGeometry(8.6, 0.24, 6.9, 5, 0.12), board);
  slab.position.set(0.95, -0.12, 0);
  model.add(slab);

  const pads: THREE.Matrix4[] = [];
  for (let i = 0; i < 17; i++)
    for (const side of [-1, 1])
      pads.push(new THREE.Matrix4().makeTranslation(-2.85 + i * 0.475, -0.1, side * 3.42));
  const padMesh = new THREE.InstancedMesh(new RoundedBoxGeometry(0.24, 0.27, 0.3, 2, 0.04), gold, pads.length);
  pads.forEach((matrix, i) => padMesh.setMatrixAt(i, matrix));
  model.add(padMesh);

  // Traces from the rings to the flash and to the pads.
  const strip = (x: number, z: number, width: number, depth: number) => {
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(width, 0.02, depth), trace);
    mesh.position.set(x, 0.012, z);
    model.add(mesh);
  };
  for (let i = 0; i < 6; i++) strip(2.95, -0.75 + i * 0.3, 1.1, 0.045);
  for (let i = 0; i < 9; i++)
    for (const side of [-1, 1]) strip(-1.9 + i * 0.475, side * 2.95, 0.045, 0.75);
  for (let i = 0; i < 4; i++)
    for (const side of [-1, 1]) strip(3.3 + i * 0.475, side * 2.3, 0.045, 1.9);

  // ---- metal rings around the die. They dip and rise when the pointer or a signal passes.
  const rings = Array.from({ length: 5 }, (_, i) => {
    const mesh = new THREE.Mesh(ringGeometry(1.62 + i * 0.2, 0.1), metal);
    model.add(mesh);
    return mesh;
  });

  // ---- the die and the flash
  const die = new THREE.Mesh(new RoundedBoxGeometry(3.06, 0.34, 3.06, 4, 0.1), base);
  die.position.y = DIE / 2;
  model.add(die);
  const flash = new THREE.Mesh(new RoundedBoxGeometry(1.42, 0.42, 2.5, 4, 0.08), base);
  flash.position.set(3.93, FLASH / 2, 0.09);
  model.add(flash);

  const glow = glowTexture();
  const blocks = new Map(
    ids.map((id): [BlockId, Block] => {
      const place = places[id];
      const material = new THREE.MeshStandardMaterial({ metalness: 0.55, roughness: 0.34 });
      const mesh = new THREE.Mesh(
        new RoundedBoxGeometry(place.width, place.height, place.depth, 4, 0.05),
        material,
      );
      mesh.position.set(place.x, place.y + place.height / 2 - 0.02, place.z);
      const light = new THREE.Sprite(
        new THREE.SpriteMaterial({
          map: glow,
          transparent: true,
          depthWrite: false,
          blending: THREE.AdditiveBlending,
          toneMapped: false,
        }),
      );
      light.position.set(place.x, place.y + place.height + 0.05, place.z);
      light.scale.set(place.width * 2.1, place.depth * 2.1, 1);
      model.add(mesh, light);
      return [id, { mesh, material, light, level: 0, wanted: 0 }];
    }),
  );
  // A grid of memory cells on the RAM, and lines on the cores.
  const cells = new THREE.InstancedMesh(new THREE.BoxGeometry(0.17, 0.03, 0.17), trace, 8 * 3);
  for (let i = 0; i < 24; i++)
    cells.setMatrixAt(
      i,
      new THREE.Matrix4().makeTranslation(
        -0.36 - 0.84 + (i % 8) * 0.24,
        DIE + 0.165,
        0.32 - 0.24 + Math.floor(i / 8) * 0.24,
      ),
    );
  model.add(cells);

  // ---- signals that travel between blocks
  const signalMaterial = new THREE.ShaderMaterial({
    vertexShader: /* glsl */ `
      varying float along;
      void main() { along = uv.x; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }
    `,
    fragmentShader: /* glsl */ `
      varying float along;
      uniform float time, shine;
      uniform vec3 accent;
      void main() {
        float head = fract(along - time * 0.55);
        float pulse = smoothstep(0.55, 1.0, head);
        float light = 0.35 + pulse * 0.9;
        gl_FragColor = vec4(mix(accent, vec3(1.0), pulse * pulse * shine), light);
      }
    `,
    uniforms: { time: { value: 0 }, shine: { value: 0 }, accent: { value: new THREE.Vector3() } },
    transparent: true,
    depthWrite: false,
  });
  let signals: THREE.Mesh[] = [];
  const top = (id: BlockId) => {
    const place = places[id];
    return new THREE.Vector3(place.x, place.y + place.height, place.z);
  };

  // ---- light
  const key = new THREE.DirectionalLight('#ffffff', 1.6);
  key.position.set(-4, 8, 3);
  const follow = new THREE.PointLight('#ffffff', 40, 14, 1.8);
  follow.position.set(0, 3, 2);
  scene.add(key, follow);

  // ---- pointer
  const pointer = { x: 0, y: 0, inside: false };
  const eased = new THREE.Vector2();
  const push = new THREE.Vector2();
  const ground = new THREE.Plane(new THREE.Vector3(0, 1, 0), -0.3);
  const ray = new THREE.Raycaster();
  const hit = new THREE.Vector3(0, -9, 0);
  let ripple = -10;

  const onMove = (event: PointerEvent) => {
    const box = canvas.getBoundingClientRect();
    pointer.x = ((event.clientX - box.left) / box.width) * 2 - 1;
    pointer.y = 1 - ((event.clientY - box.top) / box.height) * 2;
    pointer.inside = Math.abs(pointer.x) <= 1 && Math.abs(pointer.y) <= 1;
  };

  const size = { width: 0, height: 0 };
  const resize = () => {
    const { clientWidth: width, clientHeight: height } = canvas;
    if (!width || !height) return;
    size.width = width;
    size.height = height;
    renderer.setSize(width, height, false);
    camera.aspect = width / height;
    const free = gap.getBoundingClientRect();
    let distance = Math.max(20.5, 35 / Math.min(camera.aspect, 2));
    let shift = [-width * 0.205, height * 0.045];
    if (free.height) {
      // On a narrow screen, it fills the gap below the text.
      const across = Math.min(width, free.height * 1.7);
      distance = (24 / camera.aspect) * (width / across);
      const middle = free.top + free.height / 2 - canvas.getBoundingClientRect().top;
      shift = [0, height / 2 - middle];
    }
    camera.position.set(-0.3, 0.66, 0.8).multiplyScalar(distance);
    camera.lookAt(free.height ? 0.8 : 0, 0, 0);
    camera.setViewOffset(width, height, shift[0], shift[1], width, height);
    camera.updateProjectionMatrix();
    flux.uniforms.ratio.value = camera.aspect;
    draw(0);
  };

  let clock = 0;
  const projected = new THREE.Vector3();
  function draw(step: number) {
    clock += step;
    const smooth = still ? 1 : 1 - Math.exp(-step * 5);
    const before = eased.clone();
    eased.x += ((still ? 0 : pointer.x) - eased.x) * smooth;
    eased.y += ((still ? 0 : pointer.y) - eased.y) * smooth;
    push.multiplyScalar(Math.exp(-step * 2.5)).add(eased.clone().sub(before).multiplyScalar(0.6));

    flux.uniforms.time.value = 20 + clock;
    flux.uniforms.pointer.value.set(eased.x / 2 + 0.5, eased.y / 2 + 0.5);
    flux.uniforms.push.value.copy(push);
    signalMaterial.uniforms.time.value = still ? 0.3 : clock;

    model.rotation.y = -0.55 + eased.x * 0.12;
    model.rotation.x = -eased.y * 0.05;
    model.position.y = still ? 0 : Math.sin(clock * 0.7) * 0.05;

    ray.setFromCamera(eased, camera);
    if (ray.ray.intersectPlane(ground, hit)) follow.position.set(hit.x, 1.7, hit.z);
    const reach = still || !pointer.inside ? 0 : Math.exp(-Math.max(0, model.worldToLocal(hit.clone()).length() - 2.4) * 0.8);
    const radius = Math.max(Math.abs(hit.x), Math.abs(hit.z));
    rings.forEach((ring, i) => {
      const at = 1.7 + i * 0.2;
      const wave = still ? 0 : Math.exp(-(((clock - ripple) * 2.6 - i * 0.5 - 0.6) ** 2) * 3) * 0.24;
      const rise = Math.exp(-((radius - at) ** 2) * 9) * 0.22 * reach;
      const wanted = 0.03 + i * 0.045 + rise + wave;
      ring.position.y += (wanted - ring.position.y) * (still ? 1 : 1 - Math.exp(-step * 9));
    });

    for (const [id, block] of blocks) {
      block.level += (block.wanted - block.level) * smooth;
      const breathe = still ? 1 : 0.88 + 0.12 * Math.sin(clock * 3);
      block.material.emissive.copy(accent);
      block.material.emissiveIntensity = block.level * 1.15 * breathe;
      block.light.material.opacity = block.level * 0.42 * breathe;
      block.mesh.position.y = places[id].y + places[id].height / 2 - 0.02 + block.level * 0.07;
      const label = labels.get(id);
      if (label && size.width) {
        projected.copy(top(id)).setY(top(id).y + 0.12);
        model.localToWorld(projected).project(camera);
        label.style.transform = `translate(${((projected.x + 1) / 2) * size.width}px, ${((1 - projected.y) / 2) * size.height}px) translate(${id === 'interrupts' ? -92 : id === 'serial' ? -8 : -50}%, -100%)`;
      }
    }
    model.updateMatrixWorld();
    renderer.clear();
    renderer.render(backdrop, camera);
    renderer.render(scene, camera);
  }

  // Draws only while the canvas is on the screen.
  let frame = 0;
  let last = 0;
  let visible = false;
  const loop = (now: number) => {
    frame = requestAnimationFrame(loop);
    draw(Math.min((now - last) / 1000, 0.05));
    last = now;
  };
  const watch = new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    cancelAnimationFrame(frame);
    if (visible && !still) {
      last = performance.now();
      frame = requestAnimationFrame(loop);
    } else if (visible) draw(0);
  });
  watch.observe(canvas);
  const measure = new ResizeObserver(resize);
  measure.observe(canvas);
  if (!still) addEventListener('pointermove', onMove, { passive: true });
  resize();

  const clearSignals = () => {
    for (const signal of signals) {
      model.remove(signal);
      signal.geometry.dispose();
    }
    signals = [];
  };

  return {
    show(active, flows) {
      for (const [id, block] of blocks) block.wanted = active.includes(id) ? 1 : 0;
      clearSignals();
      signals = flows.map(([from, to]) => {
        const [a, b] = [top(from), top(to)];
        const middle = a.clone().lerp(b, 0.5);
        middle.y += 0.5 + a.distanceTo(b) * 0.32;
        const curve = new THREE.QuadraticBezierCurve3(a, middle, b);
        const mesh = new THREE.Mesh(new THREE.TubeGeometry(curve, 64, 0.036, 8), signalMaterial);
        model.add(mesh);
        return mesh;
      });
      ripple = clock;
      if (still) draw(0);
    },
    colour(hex, dark) {
      accent.set(hex);
      flux.uniforms.accent.value = plain(hex);
      flux.uniforms.strength.value = dark ? 0.9 : 0.5;
      const signal = new THREE.Color(hex);
      signal.offsetHSL(0, dark ? 0.1 : 0.12, dark ? 0.12 : -0.14);
      signalMaterial.uniforms.accent.value = plain(`#${signal.getHexString()}`);
      signalMaterial.uniforms.shine.value = dark ? 0.8 : 0.1;
      follow.color.set(hex).lerp(new THREE.Color('#ffffff'), 0.55);
      board.color.set(dark ? '#23273a' : '#d3d4e2');
      base.color.set(dark ? '#262938' : '#b4b6c8');
      metal.color.set(dark ? '#7f829c' : '#c9cad8');
      metal.envMapIntensity = dark ? 0.85 : 0.95;
      trace.color.set(dark ? '#5a5e78' : '#9093ab');
      scene.environmentIntensity = dark ? 0.6 : 0.95;
      key.intensity = dark ? 1.1 : 1.7;
      renderer.toneMappingExposure = dark ? 1 : 1.05;
      for (const [id, block] of blocks) {
        const off = id === 'core1' || id === 'radio';
        block.material.color.set(dark ? (off ? '#2a2d3b' : '#4a4e68') : off ? '#a9abba' : '#8486a4');
        block.light.material.color.set(hex);
        // Added light would only wash out a bright page.
        block.light.visible = dark;
      }
      if (still) draw(0);
    },
    dispose() {
      cancelAnimationFrame(frame);
      watch.disconnect();
      measure.disconnect();
      removeEventListener('pointermove', onMove);
      clearSignals();
      for (const root of [scene, backdrop])
        root.traverse((object) => {
          if (!(object instanceof THREE.Mesh || object instanceof THREE.Sprite)) return;
          object.geometry.dispose();
          for (const material of [object.material].flat()) material.dispose();
        });
      signalMaterial.dispose();
      glow.dispose();
      environment.dispose();
      renderer.dispose();
    },
  };
}
