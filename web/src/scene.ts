import {
  AmbientLight,
  BoxGeometry,
  Color,
  DirectionalLight,
  InstancedMesh,
  MathUtils,
  Matrix4,
  MeshLambertMaterial,
  PerspectiveCamera,
  Raycaster,
  Scene,
  Vector2,
  WebGLRenderer,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";

const SPACING = 1.6;
/** При таких пропорциях и угле обзора мир помещается целиком. */
const FULL_ASPECT = 1.3;
const FULL_FOV = 52;
const LOW_HEIGHT = 0.35;
const TALL_HEIGHT = 2.6;
/** Сдвиг больше – это вращение мира, а не нажатие. */
const CLICK_SLOP = 5;

/** Чем бот отличается на карте. */
export interface Kind {
  color: string;
  /** Низкий кубик видно и без различения цветов. */
  low?: boolean;
  /** Высокий столбик виден среди обычных. */
  tall?: boolean;
}

/** Показывает ботов кубиками. Только читает снимки ядра и ничего не решает. */
export class WorldScene {
  private readonly renderer = new WebGLRenderer({ antialias: true });
  private readonly scene = new Scene();
  private readonly camera = new PerspectiveCamera(FULL_FOV, 1, 0.1, 2000);
  private readonly controls: OrbitControls;
  private readonly bots: InstancedMesh;
  private readonly side: number;

  /** `onPick` получает номер бота, на кубик которого нажали. */
  constructor(container: HTMLElement, population: number, onPick: (bot: number) => void) {
    this.scene.background = new Color("#14171c");
    this.scene.add(new AmbientLight("#ffffff", 1.5));
    const sun = new DirectionalLight("#ffffff", 2.5);
    sun.position.set(1, 2, 1.5);
    this.scene.add(sun);

    this.bots = new InstancedMesh(new BoxGeometry(), new MeshLambertMaterial(), population);
    this.side = Math.ceil(Math.sqrt(population));
    this.scene.add(this.bots);

    const size = this.side * SPACING;
    this.camera.position.set(size * 0.6, size * 0.7, size * 0.8);
    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    // Ближний угол мира крупнее дальнего, поэтому смотрим чуть ниже середины.
    this.controls.target.set(0, -size * 0.12, 0);
    this.controls.update();
    this.controls.maxPolarAngle = Math.PI / 2.1;

    // Вертикальное движение пальца прокручивает страницу, горизонтальное вращает мир.
    this.renderer.domElement.style.touchAction = "pan-y";
    this.controls.addEventListener("change", () => this.render());

    let pressed = { x: 0, y: 0 };
    this.renderer.domElement.addEventListener("pointerdown", ({ clientX: x, clientY: y }) => {
      pressed = { x, y };
    });
    this.renderer.domElement.addEventListener("click", ({ clientX, clientY }) => {
      if (Math.hypot(clientX - pressed.x, clientY - pressed.y) > CLICK_SLOP) return;
      const bot = this.pick(clientX, clientY);
      if (bot !== undefined) onPick(bot);
    });

    container.append(this.renderer.domElement);
    this.renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
    new ResizeObserver(() => {
      const { clientWidth, clientHeight } = container;
      if (clientWidth === 0 || clientHeight === 0) return;
      this.renderer.setSize(clientWidth, clientHeight);
      this.camera.aspect = clientWidth / clientHeight;
      // В узком окне расширяем угол, чтобы края мира не обрезались.
      const widen = Math.max(1, FULL_ASPECT / this.camera.aspect);
      const half = Math.tan(MathUtils.degToRad(FULL_FOV / 2)) * widen;
      this.camera.fov = MathUtils.radToDeg(2 * Math.atan(half));
      this.camera.updateProjectionMatrix();
      this.render();
    }).observe(container);
  }

  /** `bots` – номер вида каждого бота в списке `kinds`. */
  update(bots: Uint8Array, kinds: readonly Kind[]): void {
    const matrix = new Matrix4();
    const colors = kinds.map(({ color }) => new Color(color));
    const heights = kinds.map(({ low, tall }) => (tall ? TALL_HEIGHT : low ? LOW_HEIGHT : 1));
    bots.forEach((kind, i) => {
      const height = heights[kind] ?? 1;
      const x = ((i % this.side) - (this.side - 1) / 2) * SPACING;
      const z = (Math.floor(i / this.side) - (this.side - 1) / 2) * SPACING;
      this.bots.setMatrixAt(i, matrix.makeScale(1, height, 1).setPosition(x, height / 2, z));
      const color = colors[kind];
      if (color) this.bots.setColorAt(i, color);
    });
    this.bots.instanceMatrix.needsUpdate = true;
    if (this.bots.instanceColor) this.bots.instanceColor.needsUpdate = true;
    this.render();
  }

  private pick(x: number, y: number): number | undefined {
    const box = this.renderer.domElement.getBoundingClientRect();
    const point = new Vector2(
      ((x - box.left) / box.width) * 2 - 1,
      1 - ((y - box.top) / box.height) * 2,
    );
    const ray = new Raycaster();
    ray.setFromCamera(point, this.camera);
    // Высота кубиков меняется, а границы мира three.js запоминает с первого раза.
    this.bots.computeBoundingSphere();
    return ray.intersectObject(this.bots)[0]?.instanceId;
  }

  private render(): void {
    this.renderer.render(this.scene, this.camera);
  }
}
