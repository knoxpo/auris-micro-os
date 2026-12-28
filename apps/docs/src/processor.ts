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
import type { Outlet, Outlets } from './lanes';

/*
 * The processor on the home page: silicon in its package, on a board with its flash. The parts
 * stand still, and light runs along the paths that `circuit.ts` draws.
 *
 * It is not the logo. The brand guide does not allow the glyph to be turned or made 3D.
 */

export interface Scene {
  colour(accent: string, dark: boolean): void;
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
};

/** A material that shows a map of paths, and moves light along them. */
function withPaths(
  material: THREE.MeshStandardMaterial,
  map: THREE.Texture,
  { pace, fade }: { pace: number; fade: boolean },
) {
  material.defines = { ...material.defines, USE_UV: '' };
  material.transparent = fade;
  material.onBeforeCompile = (shader) => {
    Object.assign(shader.uniforms, shared, { paths: { value: map } });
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
        uniform sampler2D paths;
        uniform float time, idle, power, ink;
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
        vec2 away = place.xz - pointer.xz;
        float close = exp(-dot(away, away) * 0.55);
        diffuseColor.rgb = mix(diffuseColor.rgb, path, covered * 0.85);
        diffuseColor.rgb = mix(diffuseColor.rgb, accent * 0.55, covered * ink * min(1.0, signal * 1.4 + close * 0.6));`,
      )
      .replace(
        '#include <metalnessmap_fragment>',
        '#include <metalnessmap_fragment>\nmetalnessFactor = mix(metalnessFactor, 0.85, covered);',
      )
      .replace(
        '#include <emissivemap_fragment>',
        /* glsl */ `#include <emissivemap_fragment>
        totalEmissiveRadiance += covered * power * (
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
  uniform float time, ratio, strength;
  uniform vec2 pointer, middle;
  uniform vec3 tint;
  float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
  void main() {
    vec2 p = vec2((at.x - middle.x) * ratio, at.y - middle.y);
    vec2 q = vec2((at.x - pointer.x) * ratio, at.y - pointer.y);
    p += q * exp(-dot(q, q) * 7.0) * 0.45;
    float wave = sin(p.x * 3.1 + time * 0.16) * 0.05 + sin(p.x * 1.7 - time * 0.11 + 2.0) * 0.07;
    float light = exp(-dot(p, p) * 3.2) * 0.5;
    float line = p.y - wave - p.x * 0.22;
    light += exp(-line * line * 26.0) * exp(-p.x * p.x * 0.9) * 0.42;
    light += exp(-dot(q, q) * 16.0) * 0.1;
    light = clamp(light * strength + (hash(at * 917.0 + fract(time)) - 0.5) * 0.02, 0.0, 1.0);
    light *= smoothstep(0.0, 0.25, at.y);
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

/**
 * Draws on `canvas` until `dispose`. If `gap` has a height, the processor goes there, and
 * otherwise to the right half. With `still`, nothing moves by itself. `outlets` is told where the
 * lanes that leave the board begin.
 * Throws if the browser has no WebGL.
 */
export function createProcessor(canvas: HTMLCanvasElement, gap: HTMLElement, still: boolean, outlets: Outlets, layout: Layout): Scene {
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
    model.add(mesh);
    return mesh;
  };
  const many = (geometry: THREE.BufferGeometry, material: THREE.Material, places: THREE.Matrix4[]) => {
    const mesh = new THREE.InstancedMesh(geometry, material, places.length);
    places.forEach((place, i) => mesh.setMatrixAt(i, place));
    mesh.castShadow = mesh.receiveShadow = true;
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

  const board = withPaths(new THREE.MeshStandardMaterial({ metalness: 0.2, roughness: 0.55 }), maps.board, { pace: 0.16, fade: true });
  const carrier = withPaths(new THREE.MeshStandardMaterial({ metalness: 0.3, roughness: 0.42 }), maps.package, { pace: 0.42, fade: false });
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
    { pace: 0.3, fade: false },
  );
  const edge = new THREE.MeshStandardMaterial({ metalness: 0.5, roughness: 0.4 });
  const gold = new THREE.MeshStandardMaterial({ color: '#d3ab62', metalness: 1, roughness: 0.26 });
  const steel = new THREE.MeshStandardMaterial({ metalness: 1, roughness: 0.2 });
  const plastic = new THREE.MeshStandardMaterial({ metalness: 0.1, roughness: 0.5 });
  const ceramic = new THREE.MeshStandardMaterial({ metalness: 0, roughness: 0.6 });

  const flat = (half: number) => new THREE.PlaneGeometry(half * 2, half * 2).rotateX(-Math.PI / 2);
  add(flat(BOARD), board).castShadow = false;
  // The package, its contacts and its metal frame.
  add(new RoundedBoxGeometry(PACKAGE * 2, TOP, PACKAGE * 2, 3, 0.05), edge, 0, TOP / 2);
  add(flat(PACKAGE - 0.05), carrier, 0, TOP + 0.002).castShadow = false;
  add(frame(PACKAGE - 0.5, 0.34, 0.2), steel, 0, TOP);
  const sides = [0, 1, 2, 3];
  const contacts = Array.from({ length: LEADS }, (_, i) => i);
  many(
    new RoundedBoxGeometry(0.3, 0.12, 0.2, 2, 0.03),
    gold,
    sides.flatMap((side) =>
      contacts.map((i) => turned(side).multiply(new THREE.Matrix4().makeTranslation(PACKAGE + 0.08, 0.06, leadAt(i)))),
    ),
  );
  // The silicon, and the wires that connect it to the package.
  add(new THREE.BoxGeometry(DIE * 2, 0.13, DIE * 2), edge, 0, TOP + 0.065);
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
  add(mergeGeometries(wires), gold);
  for (const wire of wires) wire.dispose();

  // The flash, the crystal and the small parts around them.
  add(new RoundedBoxGeometry(FLASH.width, 0.5, FLASH.depth, 4, 0.06), plastic, FLASH.x, 0.33, FLASH.z);
  many(
    new RoundedBoxGeometry(0.5, 0.08, 0.26, 2, 0.03),
    gold,
    [-1, 1].flatMap((side) =>
      [0, 1, 2, 3].map((i) =>
        new THREE.Matrix4().makeTranslation(FLASH.x + side * (FLASH.width / 2 + 0.14), 0.06, FLASH.z + (i - 1.5) * 0.7),
      ),
    ),
  );
  add(new RoundedBoxGeometry(CRYSTAL.width, 0.4, CRYSTAL.depth, 6, 0.16), steel, CRYSTAL.x, 0.22, CRYSTAL.z);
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
  many(new RoundedBoxGeometry(0.28, 0.24, 0.12, 2, 0.03), steel, small.flatMap((place) => [spot(place, -0.2), spot(place, 0.2)]));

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

  const tilt = ({ x, y }: THREE.Vector2) => {
    model.rotation.set(-y * 0.035, 0.62 + x * 0.06, 0);
    model.updateMatrixWorld();
  };
  const rest = eased.clone();
  const place = new THREE.Vector3();
  /** Where the lanes that leave the board are on the canvas, in the pixels of the page. */
  const findOutlets = () =>
    layouts[layout].exits.map(({ side, index }) =>
      [PACKAGE + 0.2, PACKAGE + 1.2].map((out) => {
        if (side === 'left') place.set(-out, 0.01, leadAt(index));
        else place.set(leadAt(index), 0.01, out);
        place.applyMatrix4(model.matrixWorld).project(camera);
        return [((place.x + 1) / 2) * canvas.clientWidth, ((1 - place.y) / 2) * canvas.clientHeight];
      }) as Outlet,
    );

  function draw(step: number) {
    shared.time.value += step;
    eased.lerp(wanted, still ? 1 : 1 - Math.exp(-step * 4));
    tilt(eased);
    outlets.now = findOutlets();
    outlets.changed?.();
    ray.setFromCamera(eased, camera);
    if (ray.ray.intersectPlane(ground, hit)) {
      if (!still) shared.pointer.value.copy(hit);
      lamp.position.copy(model.worldToLocal(hit.clone().setY(2.6)));
    }
    glow.uniforms.pointer.value.set(eased.x / 2 + 0.5, eased.y / 2 + 0.5);
    renderer.clear();
    renderer.render(backdrop, camera);
    renderer.render(scene, camera);
  }

  const resize = () => {
    const { clientWidth: width, clientHeight: height } = canvas;
    if (!width || !height) return;
    renderer.setSize(width, height, false);
    camera.aspect = width / height;
    const free = gap.getBoundingClientRect();
    let distance = Math.max(24, 42 / Math.min(camera.aspect, 2.2));
    let middle: [number, number] = [0.7, 0.5];
    if (free.height) {
      distance = (22 / camera.aspect) * (width / Math.min(width, free.height * 1.25));
      middle = [0.5, (free.top + free.height / 2 - canvas.getBoundingClientRect().top) / height];
    }
    camera.position.set(0, 0.8, 0.6).normalize().multiplyScalar(distance);
    camera.lookAt(0, 0, 0);
    camera.setViewOffset(width, height, (0.5 - middle[0]) * width, (0.5 - middle[1]) * height, width, height);
    camera.updateProjectionMatrix();
    glow.uniforms.ratio.value = camera.aspect;
    glow.uniforms.middle.value.set(middle[0], 1 - middle[1]);
    camera.updateMatrixWorld();
    tilt(rest);
    outlets.rest = findOutlets();
    draw(0);
  };

  // Draws only while the canvas is on the screen.
  let request = 0;
  let last = 0;
  const loop = (now: number) => {
    request = requestAnimationFrame(loop);
    draw(Math.min((now - last) / 1000, 0.05));
    last = now;
  };
  const watch = new IntersectionObserver(([entry]) => {
    cancelAnimationFrame(request);
    if (!entry.isIntersecting) return;
    if (still) return draw(0);
    last = performance.now();
    request = requestAnimationFrame(loop);
  });
  const measure = new ResizeObserver(resize);
  if (still) shared.time.value = 3;
  else addEventListener('pointermove', onMove, { passive: true });

  return {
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
      edge.color.set(dark ? '#262a3d' : '#b9bbcd');
      steel.color.set(dark ? '#7d809a' : '#d4d5e0');
      plastic.color.set(dark ? '#1b1d29' : '#33364a');
      ceramic.color.set(dark ? '#4a4457' : '#a99f9b');
      lamp.color.set(hex).lerp(new THREE.Color('#ffffff'), 0.5);
      lamp.intensity = dark ? 34 : 14;
      key.intensity = dark ? 1.5 : 2.1;
      scene.environmentIntensity = dark ? 0.55 : 0.85;
      glow.uniforms.tint.value = screen(hex);
      glow.uniforms.strength.value = dark ? 0.62 : 0.34;
      renderer.shadowMap.needsUpdate = true;
      watch.observe(canvas);
      measure.observe(canvas);
      resize();
    },
    dispose() {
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
      for (const map of Object.values(maps)) map.dispose();
      environment.dispose();
      renderer.dispose();
    },
  };
}
