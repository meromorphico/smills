
interface Particle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  size: number;
  alpha: number;
  decay: number;
  color: string;
}

export class PixelExplosion {
  private canvas: HTMLCanvasElement;
  private ctx: CanvasRenderingContext2D;
  private particles: Particle[] = [];
  private animationId: number = 0;
  private active = false;
  private lastTime = 0;
  private spriteCache = new Map<string, HTMLCanvasElement>();

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d')!;
    this.initSprites();
    this.resize();
    window.addEventListener('resize', this.onResize);
  }

  private initSprites() {
    if (typeof document === 'undefined') return;
    const colors = ['#ffffff', '#d4d4d4', '#8a8a8a'];
    const sizes = [1, 2, 3, 4, 5];

    for (const color of colors) {
      for (const size of sizes) {
        const key = `${color}-${size}`;
        const sc = document.createElement('canvas');
        const pad = Math.ceil(size * 2);
        const dim = size + pad * 2;
        sc.width = dim;
        sc.height = dim;
        const sctx = sc.getContext('2d');
        if (sctx) {
          sctx.shadowColor = color;
          sctx.shadowBlur = size * 2;
          sctx.fillStyle = color;
          sctx.fillRect(pad, pad, size, size);
        }
        this.spriteCache.set(key, sc);
      }
    }
  }

  private onResize = () => this.resize();

  resize() {
    this.canvas.width = window.innerWidth;
    this.canvas.height = window.innerHeight;
  }

  explode(originX: number, originY: number, count: number = 400) {
    if (this.animationId) {
      cancelAnimationFrame(this.animationId);
      this.animationId = 0;
    }
    this.particles = [];
    this.active = true;
    this.lastTime = performance.now();

    for (let i = 0; i < count; i++) {
      const angle = Math.random() * Math.PI * 2;
      const speed = 2 + Math.random() * 12;
      const size = Math.max(1, Math.min(5, Math.round(1 + Math.random() * 4)));

      this.particles.push({
        x: originX + (Math.random() - 0.5) * 60,
        y: originY + (Math.random() - 0.5) * 40,
        vx: Math.cos(angle) * speed,
        vy: Math.sin(angle) * speed - Math.random() * 3,
        size,
        alpha: 0.8 + Math.random() * 0.2,
        decay: 0.008 + Math.random() * 0.015,
        color: Math.random() < 0.7 ? '#ffffff' : Math.random() < 0.5 ? '#d4d4d4' : '#8a8a8a',
      });
    }

    this.animate();
  }

  private animate = () => {
    if (!this.active) return;

    const now = performance.now();
    const dtSec = Math.min(0.08, Math.max(0.001, (now - this.lastTime) * 0.001));
    this.lastTime = now;
    const dtNorm = dtSec * 60;

    this.ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);

    let aliveCount = 0;

    for (const p of this.particles) {
      if (p.alpha <= 0) continue;

      p.x += p.vx * dtNorm;
      p.y += p.vy * dtNorm;
      p.vy += 0.15 * dtNorm;
      p.vx *= Math.pow(0.99, dtNorm);
      p.alpha -= p.decay * dtNorm;

      if (p.alpha > 0) {
        aliveCount++;
        this.ctx.globalAlpha = p.alpha;

        const key = `${p.color}-${p.size}`;
        const sprite = this.spriteCache.get(key);
        if (sprite) {
          const pad = Math.ceil(p.size * 2);
          this.ctx.drawImage(sprite, Math.floor(p.x - pad), Math.floor(p.y - pad));
        } else {
          this.ctx.fillStyle = p.color;
          this.ctx.fillRect(Math.floor(p.x), Math.floor(p.y), p.size, p.size);
        }
      }
    }

    this.ctx.globalAlpha = 1;

    if (aliveCount > 0) {
      this.animationId = requestAnimationFrame(this.animate);
    } else {
      this.active = false;
      this.ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
    }
  };

  destroy() {
    this.active = false;
    cancelAnimationFrame(this.animationId);
    window.removeEventListener('resize', this.onResize);
    this.spriteCache.clear();
  }

  get isActive() {
    return this.active;
  }
}
