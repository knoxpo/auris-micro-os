import * as THREE from 'three';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import {
  BOARD,
  boardPaths,
  CRYSTAL,
  DIE,
  dieSurface,
  type Drawing,
  diePaths,
  FLASH,
  LEADS,
  type Layout,
  layouts,
  leadAt,
  PACKAGE,
  packagePaths,
  WIRES,
  wireAt,
} from './circuit';
import { ARRIVE, END, momentAt, type Part, parts, rest as settled } from './intro';
import type { Outlet, Outlets } from '@/lib/lanes';

/*
 * The processor on the home page: silicon in its package, on a board with its flash. The parts
 * stand still, and light runs along the paths that `circuit.ts` draws.
 *
 * It is not the logo. The brand guide does not allow the glyph to be turned or made 3D. In the
 * opening, the flat glyph of intro-mark.ts lies exactly on the rim and the silicon until they come.
 */

export interface Scene {
  colour(accent: string, dark: boolean): void;
  /** Done when there is something to see. */
  ready: Promise<void>;
  /** Goes through the rest of the opening quickly. */
  hurry(): void;
  dispose(): void;
}

const TOP = 0.26; // of the package
const DIE_TOP = TOP + 0.13;

/** What the surfaces with paths share. */
const shared = {
  time: { value: 0 },
  accent: { value: new THREE.Color() },
  path: { value: new THREE.Color() },
  spark: { value: new THREE.Color() },
  pointer: { value: new THREE.Vector3(0, 0, 99) },
  idle: { value: 0.1 },
  power: { value: 1 },
  /** 1 on a bright board, where a signal colours its path instead of glowing. */
  ink: { value: 0 },
  /** How much brighter the paths are in the opening of the home page, see intro.ts. */
  surge: { value: settled.surge },
};
/** How much of each part is there. All of them, except in that opening. */
const there = Object.fromEntries(parts.map((part) => [part, { value: 1 }])) as Record<Part, { value: number }>;

/**
 * A material without paths. In the opening, its pieces light up and are there, those in the middle
 * of a side first. With `traced`, it is one piece that light draws around the middle.
 */
function plain<M extends THREE.MeshStandardMaterial>(material: M, part: Part, traced = false): M {
  material.transparent = true;
  material.customProgramCacheKey = () => `plain ${traced}`;
  material.onBeforeCompile = (shader) => {
    Object.assign(shader.uniforms, shared, { there: there[part] });
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', '#include <common>\nvarying vec3 place;\nvarying float late;')
      .replace(
        '#include <project_vertex>',
        /* glsl */ `#include <project_vertex>
        vec4 own = vec4(transformed, 1.0);
        vec4 root = vec4(0.0, 0.0, 0.0, 1.0);
        #ifdef USE_INSTANCING
          own = instanceMatrix * own;
          root = instanceMatrix * root;
        #endif
        place = (modelMatrix * own).xyz;
        root = modelMatrix * root;
        late = min(1.0, min(abs(root.x), abs(root.z)) / 3.1);`,
      );
    shader.fragmentShader = shader.fragmentShader
      .replace(
        '#include <common>',
        '#include <common>\nvarying vec3 place;\nvarying float late;\nuniform float there, ink;\nuniform vec3 accent;',
      )
      .replace(
        '#include <color_fragment>',
        traced
          ? /* glsl */ `#include <color_fragment>
        // Two lights start in the middle of opposite sides, and each draws one half.
        float turn = fract(atan(place.z, place.x) / 3.14159265);
        float front = there * 1.12;
        float shown = 1.0 - smoothstep(front - 0.12, front, turn);
        float heat = exp(-pow((front - 0.06 - turn) * 7.0, 2.0)) * (1.0 - smoothstep(0.9, 1.0, there)) * 2.4;`
          : /* glsl */ `#include <color_fragment>
        float shown = smoothstep(late * 0.55, late * 0.55 + 0.45, there);
        float heat = shown * (1.0 - shown) * 1.1;`,
      )
      .replace(
        '#include <emissivemap_fragment>',
        /* glsl */ `#include <emissivemap_fragment>
        if (shown < 0.004) discard;
        diffuseColor.a *= shown;
        diffuseColor.rgb = mix(diffuseColor.rgb, accent, min(1.0, heat) * ink);
        totalEmissiveRadiance += accent * heat * (1.0 - ink);`,
      );
  };
  return material;
}

/**
 * A material that shows a map of paths, and moves light along them. In the opening, the paths grow
 * with the part `lines`, outwards or towards the silicon, and their ground comes with `ground`.
 */
function withPaths(
  material: THREE.MeshStandardMaterial,
  { paths, order }: Drawing,
  { pace, fade = false, inward = false, ground, lines }: { pace: number; fade?: boolean; inward?: boolean; ground: Part; lines: Part },
) {
  material.defines = { ...material.defines, USE_UV: '' };
  material.transparent = true;
  material.customProgramCacheKey = () => `paths ${pace} ${fade} ${inward}`;
  material.onBeforeCompile = (shader) => {
    Object.assign(shader.uniforms, shared, {
      paths: { value: paths },
      order: { value: order },
      ground: there[ground],
      grown: there[lines],
    });
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', '#include <common>\nvarying vec3 place;')
      .replace(
        '#include <project_vertex>',
        '#include <project_vertex>\nplace = (modelMatrix * vec4(transformed, 1.0)).xyz;',
      );
    shader.fragmentShader = shader.fragmentShader
      .replace(
        '#include <common>',
        /* glsl */ `#include <common>
        varying vec3 place;
        uniform sampler2D paths, order;
        uniform float time, idle, power, ink, surge, ground, grown;
        uniform vec3 accent, path, spark, pointer;`,
      )
      .replace(
        '#include <color_fragment>',
        /* glsl */ `#include <color_fragment>
        vec3 drawn = texture2D(paths, vUv).rgb;
        float covered = drawn.r;
        // The edges of a path are mixed with black, so divide that out again.
        float along = drawn.g / max(covered, 0.02);
        float use = drawn.b / max(covered, 0.02);
        float busy = smoothstep(0.46, 0.54, use);
        float behind = fract(along - time * ${pace.toFixed(3)} * (0.75 + use * 0.5) + use * 5.3);
        float signal = pow(behind, 9.0) * busy;
        vec2 turn = texture2D(order, vUv).rg;
        float due = ${inward ? '(1.0 - turn.r)' : 'turn.r'} * 0.65 + turn.g * 0.35;
        float front = grown * 1.06;
        covered *= 1.0 - smoothstep(front - 0.05, front, due);
        float head = covered * exp(-pow((front - due) * 11.0, 2.0)) * (1.0 - smoothstep(0.9, 1.0, grown));
        vec2 away = place.xz - pointer.xz;
        float close = exp(-dot(away, away) * 0.55);
        diffuseColor.rgb = mix(diffuseColor.rgb, path, covered * 0.85);
        diffuseColor.rgb = mix(diffuseColor.rgb, accent * 0.55, covered * ink * min(1.0, signal * 1.4 * surge + close * 0.6 + head));`,
      )
      .replace(
        '#include <metalnessmap_fragment>',
        '#include <metalnessmap_fragment>\nmetalnessFactor = mix(metalnessFactor, 0.85, covered);',
      )
      .replace(
        '#include <emissivemap_fragment>',
        /* glsl */ `#include <emissivemap_fragment>
        float solid = max(ground, covered);
        if (solid < 0.004) discard;
        diffuseColor.a *= solid;
        totalEmissiveRadiance += (accent + spark) * head * (1.0 - ink) + covered * power * surge * (
          accent * (idle * (0.35 + busy) + signal * 1.5 + close * 0.55)
          + spark * pow(behind, 46.0) * busy * 1.6);`,
      );
    if (fade)
      shader.fragmentShader = shader.fragmentShader.replace(
        '#include <opaque_fragment>',
        'diffuseColor.a *= 1.0 - smoothstep(5.6, 11.6, length(place.xz));\n#include <opaque_fragment>',
      );
  };
  return material;
}

const glowVertex = /* glsl */ `
  varying vec2 at;
  void main() { at = uv; gl_Position = vec4(position.xy, 1.0, 1.0); }
`;
/* A quiet light behind the board. The pointer bends it, and grain keeps it free of bands. */
const glowFragment = /* glsl */ `
  precision highp float;
  varying vec2 at;
  uniform float time, ratio, strength, core, size, tall, foot;
  uniform vec2 pointer, middle;
  uniform vec3 tint;
  float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
  void main() {
    vec2 p = vec2((at.x - middle.x) * ratio, (at.y - middle.y) * tall);
    float ring = length(p) / size;
    vec2 q = vec2((at.x - pointer.x) * ratio, (at.y - pointer.y) * tall);
    p += q * exp(-dot(q, q) * 7.0) * 0.45;
    float wave = sin(p.x * 3.1 + time * 0.16) * 0.05 + sin(p.x * 1.7 - time * 0.11 + 2.0) * 0.07;
    float light = exp(-dot(p, p) * 3.2) * 0.5;
    float line = p.y - wave - p.x * 0.22;
    light += exp(-line * line * 26.0) * exp(-p.x * p.x * 0.9) * 0.42;
    light += exp(-dot(q, q) * 16.0) * 0.1;
    light = light * strength + core * (exp(-ring * ring * 3.0) * 0.6 + exp(-ring * 1.3) * 0.35);
    light = clamp(light + (hash(at * 917.0 + fract(time)) - 0.5) * 0.02, 0.0, 1.0);
    light *= smoothstep(0.0, 0.25, 1.0 - (1.0 - at.y) * foot);
    gl_FragColor = vec4(tint * light, light);
  }
`;

const screen = (hex: string) => {
  const value = Number.parseInt(hex.slice(1), 16);
  return new THREE.Vector3((value >> 16) / 255, ((value >> 8) & 255) / 255, (value & 255) / 255);
};

/** Turns something made for the right side to one of the four sides. */
const turned = (side: number) => new THREE.Matrix4().makeRotationY((-side * Math.PI) / 2);

function frame(inner: number, width: number, height: number) {
  const square = (half: number, radius: number) => {
    const shape = new THREE.Shape();
    const inside = half - radius;
    shape.absarc(inside, inside, radius, 0, Math.PI / 2, false);
    shape.absarc(-inside, inside, radius, Math.PI / 2, Math.PI, false);
    shape.absarc(-inside, -inside, radius, Math.PI, Math.PI * 1.5, false);
    shape.absarc(inside, -inside, radius, Math.PI * 1.5, Math.PI * 2, false);
    shape.closePath();
    return shape;
  };
  const shape = square(inner + width, 0.36);
  shape.holes.push(square(inner, 0.24));
  const geometry = new THREE.ExtrudeGeometry(shape, {
    depth: height,
    bevelThickness: 0.03,
    bevelSize: 0.03,
    bevelSegments: 4,
    curveSegments: 16,
  });
  return geometry.rotateX(-Math.PI / 2);
}

export interface Intro {
  /** Returns false if the page did not wait. */
  begin(): boolean;
  /** Where the rim is on the canvas, in the pixels of the page, for the glyph that becomes it. */
  mark(time: number, middle: [x: number, y: number], half: number): void;
  /** The text can come. */
  arrive(): void;
  /** The processor is in its place. */
  release(): void;
}

/**
 * Draws on `canvas` until `dispose`. If `gap` has a height, the processor goes there, and
 * otherwise to the right half. With `still`, nothing moves by itself. `outlets` is told where the
 * lanes that leave the board begin.
 * With `intro`, it plays the opening of the home page, if the page still waits for it when the
 * picture can be drawn.
 * Throws if the browser has no WebGL.
 */
export function createProcessor(
  canvas: HTMLCanvasElement,
  gap: HTMLElement,
  still: boolean,
  outlets: Outlets,
  layout: Layout,
  intro?: Intro,
): Scene {
  const renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true });
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.autoClear = false;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFShadowMap;
  // Nothing moves but the light, so the shadows are drawn once.
  renderer.shadowMap.autoUpdate = false;

  const scene = new THREE.Scene();
  const generator = new THREE.PMREMGenerator(renderer);
  const room = new RoomEnvironment();
  const environment = generator.fromScene(room, 0.02);
  scene.environment = environment.texture;
  room.dispose();
  generator.dispose();

  const camera = new THREE.PerspectiveCamera(28, 1, 1, 400);
  const model = new THREE.Group();
  scene.add(model);
  const add = (geometry: THREE.BufferGeometry, material: THREE.Material, x = 0, y = 0, z = 0) => {
    const mesh = new THREE.Mesh(geometry, material);
    mesh.position.set(x, y, z);
    mesh.castShadow = mesh.receiveShadow = true;
    // From the board up, so that a part which is only half there shows what is below it.
    mesh.renderOrder = model.children.length;
    model.add(mesh);
    return mesh;
  };
  const many = (geometry: THREE.BufferGeometry, material: THREE.Material, places: THREE.Matrix4[]) => {
    const mesh = new THREE.InstancedMesh(geometry, material, places.length);
    places.forEach((place, i) => mesh.setMatrixAt(i, place));
    mesh.castShadow = mesh.receiveShadow = true;
    // From the board up, so that a part which is only half there shows what is below it.
    mesh.renderOrder = model.children.length;
    model.add(mesh);
  };

  const detail = innerWidth < 1024 ? 1024 : 2048;
  const smooth = renderer.capabilities.getMaxAnisotropy();
  const maps = {
    board: boardPaths(detail * 2, smooth, layout),
    package: packagePaths(detail, smooth),
    surface: dieSurface(detail, smooth),
    die: diePaths(detail, smooth),
  };

  const board = withPaths(new THREE.MeshStandardMaterial({ metalness: 0.2, roughness: 0.55 }), maps.board, { pace: 0.16, fade: true, ground: 'board', lines: 'lines' });
  const carrier = withPaths(new THREE.MeshStandardMaterial({ metalness: 0.3, roughness: 0.42 }), maps.package, { pace: 0.42, inward: true, ground: 'body', lines: 'threads' });
  const silicon = withPaths(
    new THREE.MeshPhysicalMaterial({
      map: maps.surface,
      bumpMap: maps.surface,
      bumpScale: 1.2,
      metalness: 0.72,
      roughness: 0.3,
      clearcoat: 1,
      clearcoatRoughness: 0.06,
    }),
    maps.die,
    { pace: 0.3, ground: 'die', lines: 'die' },
  );
  // Its own link to the surroundings: from straight above it would mirror only their lamps.
  silicon.envMap = environment.texture;
  /** The same material for several parts, because they come at different moments. */
  const edge = (part: Part) => plain(new THREE.MeshStandardMaterial({ metalness: 0.5, roughness: 0.4 }), part);
  const gold = (part: Part) => plain(new THREE.MeshStandardMaterial({ color: '#d3ab62', metalness: 1, roughness: 0.26 }), part);
  const steel = (part: Part) => plain(new THREE.MeshStandardMaterial({ metalness: 1, roughness: 0.2 }), part, part === 'rim');
  const edges = [edge('body'), edge('die')];
  const steels = [steel('rim'), steel('parts')];
  const plastic = plain(new THREE.MeshStandardMaterial({ metalness: 0.1, roughness: 0.5 }), 'parts');
  const ceramic = plain(new THREE.MeshStandardMaterial({ metalness: 0, roughness: 0.6 }), 'parts');

  const flat = (half: number) => new THREE.PlaneGeometry(half * 2, half * 2).rotateX(-Math.PI / 2);
  add(flat(BOARD), board).castShadow = false;
  // The package, its contacts and its metal frame.
  add(new RoundedBoxGeometry(PACKAGE * 2, TOP, PACKAGE * 2, 3, 0.05), edges[0], 0, TOP / 2);
  add(flat(PACKAGE - 0.05), carrier, 0, TOP + 0.002).castShadow = false;
  add(frame(PACKAGE - 0.5, 0.34, 0.2), steels[0], 0, TOP);
  const sides = [0, 1, 2, 3];
  const contacts = Array.from({ length: LEADS }, (_, i) => i);
  many(
    new RoundedBoxGeometry(0.3, 0.12, 0.2, 2, 0.03),
    gold('pins'),
    sides.flatMap((side) =>
      contacts.map((i) => turned(side).multiply(new THREE.Matrix4().makeTranslation(PACKAGE + 0.08, 0.06, leadAt(i)))),
    ),
  );
  // The silicon, and the wires that connect it to the package.
  add(new THREE.BoxGeometry(DIE * 2, 0.13, DIE * 2), edges[1], 0, TOP + 0.065);
  add(flat(DIE), silicon, 0, DIE_TOP + 0.002).castShadow = false;
  const wires = sides.flatMap((side) =>
    Array.from({ length: WIRES }, (_, i) => {
      const at = wireAt(i);
      const curve = new THREE.CubicBezierCurve3(
        new THREE.Vector3(DIE - 0.085, DIE_TOP, at),
        new THREE.Vector3(DIE - 0.03, DIE_TOP + 0.24, at),
        new THREE.Vector3(DIE + 0.24, DIE_TOP + 0.16, at),
        new THREE.Vector3(DIE + 0.42, TOP, at),
      );
      return new THREE.TubeGeometry(curve, 14, 0.0125, 6).applyMatrix4(turned(side));
    }),
  );
  add(mergeGeometries(wires), gold('wires'));
  for (const wire of wires) wire.dispose();

  // The flash, the crystal and the small parts around them.
  add(new RoundedBoxGeometry(FLASH.width, 0.5, FLASH.depth, 4, 0.06), plastic, FLASH.x, 0.33, FLASH.z);
  many(
    new RoundedBoxGeometry(0.5, 0.08, 0.26, 2, 0.03),
    gold('parts'),
    [-1, 1].flatMap((side) =>
      [0, 1, 2, 3].map((i) =>
        new THREE.Matrix4().makeTranslation(FLASH.x + side * (FLASH.width / 2 + 0.14), 0.06, FLASH.z + (i - 1.5) * 0.7),
      ),
    ),
  );
  add(new RoundedBoxGeometry(CRYSTAL.width, 0.4, CRYSTAL.depth, 6, 0.16), steels[1], CRYSTAL.x, 0.22, CRYSTAL.z);
  const all: Array<[x: number, z: number, across: boolean]> = [
    [4.75, -3.1, false], [5.25, -3.1, false], [5.75, -3.1, false], [4.9, 3.3, true], [4.9, 3.75, true],
    [1.6, -4.6, true], [2.3, -4.6, true], [-4.7, -4.5, false], [-5.2, -4.5, false], [-4.6, 4.7, true],
    [3.2, 5.1, false], [3.7, 5.1, false],
  ];
  // With short paths, the front is free for the lanes and the text.
  const small = all.filter(([, z]) => !layouts[layout].short || z < 4);
  const spot = ([x, z, across]: (typeof small)[number], shift: number) =>
    new THREE.Matrix4()
      .makeTranslation(x, 0.12, z)
      .multiply(new THREE.Matrix4().makeRotationY(across ? Math.PI / 2 : 0))
      .multiply(new THREE.Matrix4().makeTranslation(0, 0, shift));
  many(new RoundedBoxGeometry(0.26, 0.22, 0.32, 2, 0.03), ceramic, small.map((place) => spot(place, 0)));
  many(new RoundedBoxGeometry(0.28, 0.24, 0.12, 2, 0.03), steels[1], small.flatMap((place) => [spot(place, -0.2), spot(place, 0.2)]));

  const key = new THREE.DirectionalLight('#ffffff', 2);
  key.position.set(-7, 12, -5);
  key.castShadow = true;
  key.shadow.mapSize.set(2048, 2048);
  Object.assign(key.shadow.camera, { left: -10, right: 10, top: 10, bottom: -10, near: 1, far: 40 });
  key.shadow.radius = 5;
  key.shadow.normalBias = 0.03;
  const lamp = new THREE.PointLight('#ffffff', 30, 16, 1.7);
  model.add(key, key.target, lamp);

  const glow = new THREE.ShaderMaterial({
    vertexShader: glowVertex,
    fragmentShader: glowFragment,
    uniforms: {
      time: shared.time,
      ratio: { value: 1 },
      strength: { value: 0.5 },
      core: { value: 0 },
      size: { value: 1 },
      tall: { value: 1 },
      foot: { value: 1 },
      pointer: { value: new THREE.Vector2(0.7, 0.5) },
      middle: { value: new THREE.Vector2(0.72, 0.5) },
      tint: { value: new THREE.Vector3() },
    },
    transparent: true,
    blending: THREE.NoBlending,
    depthTest: false,
    depthWrite: false,
  });
  const backdrop = new THREE.Scene();
  const sheet = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), glow);
  sheet.frustumCulled = false;
  backdrop.add(sheet);

  const wanted = new THREE.Vector2(0.3, 0.1);
  const eased = wanted.clone();
  const ground = new THREE.Plane(new THREE.Vector3(0, 1, 0), -DIE_TOP);
  const ray = new THREE.Raycaster();
  const hit = new THREE.Vector3();
  const onMove = (event: PointerEvent) => {
    const box = canvas.getBoundingClientRect();
    wanted.set(
      THREE.MathUtils.clamp(((event.clientX - box.left) / box.width) * 2 - 1, -1, 1),
      THREE.MathUtils.clamp(1 - ((event.clientY - box.top) / box.height) * 2, -1, 1),
    );
  };

  /** The light of the theme, which the opening turns down. */
  const light = { glow: 0.5, around: 1 };
  /** Seconds into the opening. */
  let opening = intro ? 0 : END;
  let hurried = false;
  let now = momentAt(opening);
  /** The way of the opening: from the middle of the window to the place of the processor. */
  interface View {
    distance: number;
    middle: [x: number, y: number];
  }
  const stage = canvas.parentElement as HTMLElement;
  /** The height of the section, and of the picture. In the opening, that fills the window. */
  const size = { height: 1, shown: 1 };
  let first: View = { distance: 40, middle: [0.5, 0.5] };
  let last: View = first;
  /** The camera looks from straight above at first, and from the front in the end. */
  const look = (move: number) => {
    const width = canvas.clientWidth;
    const { height, shown } = size;
    const mix = (from: number, to: number) => from + (to - from) * move;
    const [x, y] = [mix(first.middle[0], last.middle[0]), mix(first.middle[1], last.middle[1])];
    const angle = mix(0.004, Math.atan2(0.6, 0.8));
    camera.position.set(0, Math.cos(angle), Math.sin(angle)).multiplyScalar(mix(first.distance, last.distance));
    camera.lookAt(0, 0, 0);
    camera.setViewOffset(width, height, (0.5 - x) * width, (0.5 - y) * height, width, shown);
    camera.updateMatrixWorld();
    glow.uniforms.middle.value.set(x, 1 - (y * height) / shown);
    // The picture ends at the lower edge of the window at first, and of its section in the end.
    const end = mix(shown, height);
    glow.uniforms.foot.value = shown / end;
    if (opening < END) stage.style.maskImage = `linear-gradient(#000 ${end * 0.82}px, transparent ${end}px)`;
  };
  const tilt = ({ x, y }: THREE.Vector2, move: number) => {
    model.rotation.set(-y * 0.035 * move, (0.62 + x * 0.06) * move, 0);
    model.updateMatrixWorld();
    // The shadows are drawn once, but have to turn with the model and its light.
    key.shadow.updateMatrices(key);
  };
  const rest = eased.clone();
  const place = new THREE.Vector3();
  /** A point of the model on the canvas, in the pixels of the page. */
  const onCanvas = (x: number, y: number, z: number): [x: number, y: number] => {
    place.set(x, y, z).applyMatrix4(model.matrixWorld).project(camera);
    return [((place.x + 1) / 2) * canvas.clientWidth, ((1 - place.y) / 2) * canvas.clientHeight];
  };
  /** Where the lanes that leave the board are on the canvas. */
  const findOutlets = () =>
    layouts[layout].exits.map(({ side, index }) =>
      [PACKAGE + 0.2, PACKAGE + 1.2].map((out) =>
        side === 'left' ? onCanvas(-out, 0.01, leadAt(index)) : onCanvas(leadAt(index), 0.01, out),
      ) as Outlet,
    );

  function draw(step: number) {
    if (opening < END) {
      const before = opening;
      opening += step * (hurried ? 5 : 1);
      now = momentAt(opening);
      if (before < ARRIVE && opening >= ARRIVE) intro?.arrive();
      if (opening >= END) {
        intro?.release();
        resize();
        return;
      }
      look(now.move);
    }
    for (const part of parts) there[part].value = now[part];
    shared.surge.value = now.surge;
    glow.uniforms.core.value = now.core;
    glow.uniforms.strength.value = light.glow * (0.12 * now.rim + 0.88 * now.move);
    silicon.envMapIntensity = light.around * (0.04 + 0.96 * now.move);
    scene.environmentIntensity = light.around * (0.55 + 0.45 * now.move);
    // The signals run faster while the light goes out.
    shared.time.value += step * now.surge;
    eased.lerp(wanted, still ? 1 : 1 - Math.exp(-step * 4));
    tilt(eased, now.move);
    outlets.now = findOutlets();
    outlets.changed?.();
    ray.setFromCamera(eased, camera);
    if (ray.ray.intersectPlane(ground, hit)) {
      if (!still) shared.pointer.value.copy(hit);
      lamp.position.copy(model.worldToLocal(hit.clone().setY(2.6)));
    }
    glow.uniforms.pointer.value.set(eased.x / 2 + 0.5, eased.y / 2 + 0.5);
    if (opening < END) {
      const [x, y] = onCanvas(0, TOP + 0.23, 0);
      intro?.mark(opening, [x, y], onCanvas(PACKAGE - 0.13, TOP + 0.23, 0)[0] - x);
    }
    renderer.clear();
    renderer.render(backdrop, camera);
    renderer.render(scene, camera);
  }

  const resize = () => {
    const height = (stage.offsetParent ?? stage).clientHeight;
    const shown = opening < END ? Math.max(height, innerHeight - stage.getBoundingClientRect().top) : height;
    if (opening < END) Object.assign(stage.style, { bottom: 'auto', height: `${shown}px` });
    else Object.assign(stage.style, { bottom: '', height: '', maskImage: '' });
    const width = canvas.clientWidth;
    if (!width || !height) return;
    Object.assign(size, { height, shown });
    renderer.setSize(width, shown, false);
    camera.aspect = width / height;
    const free = gap.getBoundingClientRect();
    let distance = Math.max(24, 42 / Math.min(camera.aspect, 2.2));
    let middle: [number, number] = [0.7, 0.5];
    if (free.height) {
      distance = (22 / camera.aspect) * (width / Math.min(width, free.height * 1.25));
      middle = [0.5, (free.top + free.height / 2 - canvas.getBoundingClientRect().top) / height];
    }
    glow.uniforms.ratio.value = camera.aspect;
    glow.uniforms.tall.value = shown / height;
    last = { distance, middle };
    // In the opening, the package takes this share of the shorter side of the window.
    const wide = 0.4 * Math.min(width, innerHeight);
    first = {
      distance: (height * PACKAGE) / (wide * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2))),
      middle: [0.5, (innerHeight / 2 - canvas.getBoundingClientRect().top) / height],
    };
    glow.uniforms.size.value = wide / height;
    // The lanes are laid out for the place in the end.
    look(1);
    tilt(rest, 1);
    outlets.rest = findOutlets();
    look(now.move);
    draw(0);
  };

  // Draws only while the canvas is on the screen.
  let request = 0;
  let drawn = 0;
  const loop = (now: number) => {
    request = requestAnimationFrame(loop);
    draw(Math.min((now - drawn) / 1000, 0.05));
    drawn = now;
  };
  const watch = new IntersectionObserver(([entry]) => {
    cancelAnimationFrame(request);
    if (!entry.isIntersecting) return;
    if (still) return draw(0);
    drawn = performance.now();
    request = requestAnimationFrame(loop);
  });
  const measure = new ResizeObserver(resize);
  if (still) shared.time.value = 3;
  else addEventListener('pointermove', onMove, { passive: true });

  let gone = false;
  let started = false;
  let starting: Promise<void> | undefined;
  let done = () => {};
  const ready = new Promise<void>((resolve) => {
    done = resolve;
  });
  /** The first time, a browser needs a moment for the shaders. The page goes on meanwhile. */
  const start = async () => {
    await Promise.all([renderer.compileAsync(scene, camera), renderer.compileAsync(backdrop, camera)]);
    if (gone) return;
    if (intro && !intro.begin()) {
      opening = END;
      now = settled;
    }
    started = true;
    watch.observe(canvas);
    measure.observe(canvas);
    resize();
    done();
  };

  return {
    ready,
    colour(hex, dark) {
      shared.accent.value.set(hex);
      shared.spark.value.set(dark ? '#e9e9ff' : hex);
      shared.path.value.set(dark ? '#565a86' : '#a3a5c6');
      shared.idle.value = dark ? 0.16 : 0.05;
      shared.power.value = dark ? 1.6 : 0.3;
      shared.ink.value = dark ? 0 : 1;
      silicon.color.set(dark ? '#a9a8f5' : '#a3a2ea');
      board.color.set(dark ? '#191c2b' : '#e4e4ec');
      carrier.color.set(dark ? '#191c2b' : '#d2d3e0');
      for (const edge of edges) edge.color.set(dark ? '#262a3d' : '#b9bbcd');
      for (const steel of steels) steel.color.set(dark ? '#7d809a' : '#d4d5e0');
      plastic.color.set(dark ? '#1b1d29' : '#33364a');
      ceramic.color.set(dark ? '#4a4457' : '#a99f9b');
      lamp.color.set(hex).lerp(new THREE.Color('#ffffff'), 0.5);
      lamp.intensity = dark ? 34 : 14;
      key.intensity = dark ? 1.5 : 2.1;
      light.around = dark ? 0.55 : 0.85;
      glow.uniforms.tint.value = screen(hex);
      light.glow = dark ? 0.62 : 0.34;
      renderer.shadowMap.needsUpdate = true;
      if (started) resize();
      else if (!starting) starting = start();
    },
    hurry() {
      hurried = true;
    },
    dispose() {
      gone = true;
      cancelAnimationFrame(request);
      outlets.rest = null;
      watch.disconnect();
      measure.disconnect();
      removeEventListener('pointermove', onMove);
      for (const root of [scene, backdrop])
        root.traverse((object) => {
          if (!(object instanceof THREE.Mesh)) return;
          object.geometry.dispose();
          for (const material of [object.material].flat()) material.dispose();
        });
      maps.surface.dispose();
      for (const { paths, order } of [maps.board, maps.package, maps.die]) {
        paths.dispose();
        order.dispose();
      }
      environment.dispose();
      renderer.dispose();
    },
  };
}
