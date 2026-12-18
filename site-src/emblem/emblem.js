// multiSIX landing: the 3D gold "m" emblem (three.js). Bundled with esbuild into site/assets/js/emblem.js.
// API: mountEmblem(canvas, { reduced }) -> { setProgress(p), setActive(on), setPointer(x, y) }
import {
  WebGLRenderer, Scene, PerspectiveCamera, Group, Mesh, ExtrudeGeometry, MeshPhysicalMaterial,
  PMREMGenerator, DirectionalLight, Color, ACESFilmicToneMapping, SRGBColorSpace, BufferGeometry,
  Float32BufferAttribute, Points, PointsMaterial, AdditiveBlending, CanvasTexture, TorusGeometry, MathUtils
} from 'three';
import { SVGLoader } from 'three/examples/jsm/loaders/SVGLoader.js';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { MONO_D } from './mono.js';

function dotTexture() {
  const c = document.createElement('canvas');
  c.width = c.height = 64;
  const g = c.getContext('2d');
  const r = g.createRadialGradient(32, 32, 0, 32, 32, 32);
  r.addColorStop(0, 'rgba(255,240,205,1)');
  r.addColorStop(0.35, 'rgba(226,185,95,.55)');
  r.addColorStop(1, 'rgba(226,185,95,0)');
  g.fillStyle = r;
  g.fillRect(0, 0, 64, 64);
  return new CanvasTexture(c);
}

export function mountEmblem(canvas, opts = {}) {
  const reduced = !!opts.reduced;
  const renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'high-performance' });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.75));
  renderer.outputColorSpace = SRGBColorSpace;
  renderer.toneMapping = ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.05;

  const scene = new Scene();
  const pmrem = new PMREMGenerator(renderer);
  scene.environment = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;

  const camera = new PerspectiveCamera(32, 1, 0.1, 100);
  camera.position.set(0, 0, 9);

  // gold, warm key + cool-free rim so the metal reads as metal on black
  const key = new DirectionalLight(new Color('#fff1d0'), 2.4);
  key.position.set(3, 4, 6);
  scene.add(key);
  const rim = new DirectionalLight(new Color('#e2b95f'), 3.2);
  rim.position.set(-5, -1, -4);
  scene.add(rim);

  const gold = new MeshPhysicalMaterial({
    color: new Color('#d8aa52'), metalness: 1, roughness: 0.24, clearcoat: 0.35, clearcoatRoughness: 0.2,
    envMapIntensity: 1.25
  });

  // the cursive "m" from the official monogram, extruded
  const data = new SVGLoader().parse(`<svg xmlns="http://www.w3.org/2000/svg"><path d="${MONO_D}"/></svg>`);
  const shapes = [];
  for (const p of data.paths) shapes.push(...SVGLoader.createShapes(p));
  const geo = new ExtrudeGeometry(shapes, {
    depth: 14, bevelEnabled: true, bevelThickness: 3.2, bevelSize: 2.2, bevelSegments: 6, curveSegments: 24
  });
  geo.computeBoundingBox();
  const bb = geo.boundingBox;
  geo.translate(-(bb.min.x + bb.max.x) / 2, -(bb.min.y + bb.max.y) / 2, -(bb.min.z + bb.max.z) / 2);
  const s = 3.1 / (bb.max.x - bb.min.x);
  const mono = new Mesh(geo, gold);
  mono.scale.set(s, -s, s); // SVG y points down

  // a thin gold ring around it, like a coin edge seen in perspective
  const ring = new Mesh(new TorusGeometry(2.05, 0.011, 16, 220), gold);
  const ring2 = new Mesh(new TorusGeometry(2.3, 0.006, 12, 220), gold);

  const emblem = new Group();
  emblem.add(mono, ring, ring2);
  scene.add(emblem);

  // dust: gold particles drifting slowly in depth
  const N = window.innerWidth < 700 ? 260 : 620;
  const pos = new Float32Array(N * 3);
  const seed = new Float32Array(N);
  for (let i = 0; i < N; i++) {
    const r = 2.6 + Math.random() * 6.5, a = Math.random() * Math.PI * 2;
    pos[i * 3] = Math.cos(a) * r;
    pos[i * 3 + 1] = (Math.random() - 0.5) * 7;
    pos[i * 3 + 2] = Math.sin(a) * r - 2;
    seed[i] = Math.random() * 100;
  }
  const pg = new BufferGeometry();
  pg.setAttribute('position', new Float32BufferAttribute(pos, 3));
  const dust = new Points(pg, new PointsMaterial({
    size: 0.06, map: dotTexture(), transparent: true, depthWrite: false, blending: AdditiveBlending, opacity: 0.75
  }));
  scene.add(dust);

  let w = 0, h = 0;
  function resize() {
    const r = canvas.getBoundingClientRect();
    w = Math.max(1, r.width); h = Math.max(1, r.height);
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
  }
  resize();
  window.addEventListener('resize', resize);

  let progress = 0, px = 0, py = 0, tx = 0, ty = 0, active = true, raf = 0, t0 = performance.now();
  const layout = () => (w / h < 0.9 ? { x: 0.2, y: 1.8, z: -1.5, s: 0.6 } : { x: 2.05, y: -0.1, z: -0.3, s: 1 });

  function frame(now) {
    raf = 0;
    const t = (now - t0) / 1000;
    px += (tx - px) * 0.05; py += (ty - py) * 0.05;
    const L = layout();
    const p = progress;
    // hero: spins in from edge-on, then the scroll turns it and pushes it back
    const intro = reduced ? 1 : MathUtils.smootherstep(t, 0, 2.6);
    emblem.rotation.y = (1 - intro) * -1.4 + p * Math.PI * 1.15 + (reduced ? 0 : Math.sin(t * 0.45) * 0.18) + px * 0.35;
    emblem.rotation.x = py * 0.25 + (reduced ? 0 : Math.sin(t * 0.33) * 0.05) - p * 0.35;
    emblem.position.set(L.x * (1 - p * 0.6), L.y + p * 0.6, L.z - p * 3.5);
    emblem.scale.setScalar(L.s);
    ring.rotation.x = Math.PI / 2 * 0.0 + (reduced ? 0 : t * 0.12);
    ring.rotation.y = 0.35 + (reduced ? 0 : t * 0.18);
    ring2.rotation.x = 0.4 + (reduced ? 0 : -t * 0.09);
    ring2.rotation.y = -0.2 + (reduced ? 0 : t * 0.07);
    dust.rotation.y = t * 0.02 + px * 0.1;
    dust.position.y = reduced ? 0 : Math.sin(t * 0.2) * 0.15 - p * 1.5;
    renderer.render(scene, camera);
    if (active && !reduced) raf = requestAnimationFrame(frame);
  }
  const kick = () => { if (!raf) raf = requestAnimationFrame(frame); };
  kick();

  return {
    setProgress(v) { progress = Math.max(0, Math.min(1, v)); if (reduced || !active) kick(); },
    setActive(on) { active = !!on; if (on) kick(); },
    setPointer(x, y) { tx = x; ty = y; }
  };
}
