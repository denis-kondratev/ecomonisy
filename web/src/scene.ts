import {
  AmbientLight,
  BoxGeometry,
  Color,
  DirectionalLight,
  InstancedMesh,
  Matrix4,
  MeshLambertMaterial,
  PerspectiveCamera,
  Scene,
  WebGLRenderer,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";

const SPACING = 1.6;
const POOR = new Color("#3b5b8c");
const RICH = new Color("#ffd166");

/** Показывает ботов кубиками. Только читает снимки ядра и ничего не решает. */
export class WorldScene {
  private readonly renderer = new WebGLRenderer({ antialias: true });
  private readonly scene = new Scene();
  private readonly camera = new PerspectiveCamera(50, 1, 0.1, 2000);
  private readonly controls: OrbitControls;
  private readonly bots: InstancedMesh;

  constructor(container: HTMLElement, population: number) {
    this.scene.background = new Color("#14171c");
    this.scene.add(new AmbientLight("#ffffff", 1.5));
    const sun = new DirectionalLight("#ffffff", 2.5);
    sun.position.set(1, 2, 1.5);
    this.scene.add(sun);

    this.bots = new InstancedMesh(new BoxGeometry(), new MeshLambertMaterial(), population);
    const side = Math.ceil(Math.sqrt(population));
    const matrix = new Matrix4();
    for (let i = 0; i < population; i++) {
      const x = ((i % side) - (side - 1) / 2) * SPACING;
      const z = (Math.floor(i / side) - (side - 1) / 2) * SPACING;
      this.bots.setMatrixAt(i, matrix.makeTranslation(x, 0.5, z));
    }
    this.scene.add(this.bots);

    const size = side * SPACING;
    this.camera.position.set(size * 0.6, size * 0.7, size * 0.8);
    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.maxPolarAngle = Math.PI / 2.1;

    container.append(this.renderer.domElement);
    this.renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
    new ResizeObserver(() => {
      const { clientWidth, clientHeight } = container;
      if (clientWidth === 0 || clientHeight === 0) return;
      this.renderer.setSize(clientWidth, clientHeight);
      this.camera.aspect = clientWidth / clientHeight;
      this.camera.updateProjectionMatrix();
      this.render();
    }).observe(container);
  }

  /** Цвет кубика показывает деньги бота относительно самого богатого. */
  update(money: Float64Array): void {
    const max = money.reduce((a, b) => Math.max(a, b), 1);
    const color = new Color();
    money.forEach((value, i) => {
      this.bots.setColorAt(i, color.lerpColors(POOR, RICH, value / max));
    });
    if (this.bots.instanceColor) this.bots.instanceColor.needsUpdate = true;
  }

  render(): void {
    this.controls.update();
    this.renderer.render(this.scene, this.camera);
  }
}
