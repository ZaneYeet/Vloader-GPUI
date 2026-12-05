use gpui_kit::{px, PathBuilder, Pixels, Point};

#[derive(Debug, Clone, Copy)]
pub struct SpringConfig {
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

impl SpringConfig {
    pub const SNAPPY: Self = Self {
        stiffness: 380.0,
        damping: 30.0,
        mass: 1.0,
    };
    pub const LIQUID: Self = Self {
        stiffness: 240.0,
        damping: 22.0,
        mass: 1.0,
    };
    pub const GENTLE: Self = Self {
        stiffness: 160.0,
        damping: 20.0,
        mass: 1.0,
    };
}

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub config: SpringConfig,
}

impl Spring {
    pub fn new(initial: f32, config: SpringConfig) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            config,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn step(&mut self, dt: f32) -> f32 {
        let dt = dt.clamp(0.0005, 0.033);
        let sub_steps = 2;
        let sub_dt = dt / sub_steps as f32;
        for _ in 0..sub_steps {
            let force = -self.config.stiffness * (self.value - self.target);
            let damping = -self.config.damping * self.velocity;
            let accel = (force + damping) / self.config.mass.max(0.01);
            self.velocity += accel * sub_dt;
            self.value += self.velocity * sub_dt;
        }
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
        }
        self.value
    }

    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.0008 && self.velocity.abs() < 0.001
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Spring2D {
    pub x: Spring,
    pub y: Spring,
}

impl Spring2D {
    pub fn new(x: f32, y: f32, config: SpringConfig) -> Self {
        Self {
            x: Spring::new(x, config),
            y: Spring::new(y, config),
        }
    }

    pub fn set_target(&mut self, x: f32, y: f32) {
        self.x.set_target(x);
        self.y.set_target(y);
    }

    pub fn step(&mut self, dt: f32) -> (f32, f32) {
        (self.x.step(dt), self.y.step(dt))
    }

    pub fn is_settled(&self) -> bool {
        self.x.is_settled() && self.y.is_settled()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Spring3D {
    pub x: Spring,
    pub y: Spring,
    pub z: Spring,
}

impl Spring3D {
    pub fn new(x: f32, y: f32, z: f32, config: SpringConfig) -> Self {
        Self {
            x: Spring::new(x, config),
            y: Spring::new(y, config),
            z: Spring::new(z, config),
        }
    }

    pub fn set_target(&mut self, x: f32, y: f32, z: f32) {
        self.x.set_target(x);
        self.y.set_target(y);
        self.z.set_target(z);
    }

    pub fn step(&mut self, dt: f32) -> (f32, f32, f32) {
        (self.x.step(dt), self.y.step(dt), self.z.step(dt))
    }
}

pub fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

#[derive(Debug, Clone, Copy)]
pub struct CubicBezierSegment {
    pub p0: [f32; 2],
    pub p1: [f32; 2],
    pub p2: [f32; 2],
    pub p3: [f32; 2],
    pub lift: bool,
}

impl CubicBezierSegment {
    pub fn eval(&self, t: f32) -> [f32; 2] {
        let u = 1.0 - t;
        let tt = t * t;
        let uu = u * u;
        let uuu = uu * u;
        let ttt = tt * t;
        [
            uuu * self.p0[0]
                + 3.0 * uu * t * self.p1[0]
                + 3.0 * u * tt * self.p2[0]
                + ttt * self.p3[0],
            uuu * self.p0[1]
                + 3.0 * uu * t * self.p1[1]
                + 3.0 * u * tt * self.p2[1]
                + ttt * self.p3[1],
        ]
    }

    pub fn approx_len(&self) -> f32 {
        let mut len = 0.0;
        let mut prev = self.p0;
        for i in 1..=16 {
            let p = self.eval(i as f32 / 16.0);
            let dx = p[0] - prev[0];
            let dy = p[1] - prev[1];
            len += (dx * dx + dy * dy).sqrt();
            prev = p;
        }
        len.max(1.0)
    }
}

#[derive(Debug, Clone)]
pub struct StrokePath {
    pub segments: Vec<CubicBezierSegment>,
    pub lengths: Vec<f32>,
    pub total_length: f32,
}

impl StrokePath {
    pub fn new(segments: Vec<CubicBezierSegment>) -> Self {
        let lengths: Vec<f32> = segments.iter().map(|s| s.approx_len()).collect();
        let total_length = lengths.iter().sum::<f32>().max(1.0);
        Self {
            segments,
            lengths,
            total_length,
        }
    }

    /// Samples the progressive path up to `progress` in `0.0..=1.0`, returning
    /// the GPUI `PathBuilder` and the active pen-tip position in local coordinates.
    pub fn build_progressive(
        &self,
        progress: f32,
        origin: Point<Pixels>,
        scale: f32,
        stroke_width: f32,
    ) -> (Option<gpui_kit::Path>, Option<Point<Pixels>>) {
        let p = progress.clamp(0.0, 1.0);
        if p <= 0.001 || self.segments.is_empty() {
            return (None, None);
        }

        let target_len = p * self.total_length;
        let mut acc = 0.0;
        let mut builder = PathBuilder::stroke(px(stroke_width));
        let mut tip = self.segments[0].p0;

        let to_pt = |xy: [f32; 2]| -> Point<Pixels> {
            Point::new(origin.x + px(xy[0] * scale), origin.y + px(xy[1] * scale))
        };

        for (i, seg) in self.segments.iter().enumerate() {
            let seg_len = self.lengths[i];
            if i == 0 || seg.lift {
                builder.move_to(to_pt(seg.p0));
            }
            if acc + seg_len <= target_len {
                builder.cubic_bezier_to(to_pt(seg.p3), to_pt(seg.p1), to_pt(seg.p2));
                tip = seg.p3;
                acc += seg_len;
            } else {
                let local_t = ((target_len - acc) / seg_len).clamp(0.0, 1.0);
                // De Casteljau split at local_t
                let q0 = lerp2(seg.p0, seg.p1, local_t);
                let q1 = lerp2(seg.p1, seg.p2, local_t);
                let q2 = lerp2(seg.p2, seg.p3, local_t);
                let r0 = lerp2(q0, q1, local_t);
                let r1 = lerp2(q1, q2, local_t);
                let s = lerp2(r0, r1, local_t);
                builder.cubic_bezier_to(to_pt(s), to_pt(q0), to_pt(r0));
                tip = s;
                break;
            }
        }

        let built = builder.build().ok();
        (built, Some(to_pt(tip)))
    }

    pub fn checkmark() -> Self {
        Self::new(vec![
            CubicBezierSegment {
                p0: [0.0, 8.0],
                p1: [2.0, 10.0],
                p2: [4.5, 13.0],
                p3: [6.5, 15.0],
                lift: true,
            },
            CubicBezierSegment {
                p0: [6.5, 15.0],
                p1: [9.5, 11.0],
                p2: [14.0, 5.0],
                p3: [18.0, 1.0],
                lift: false,
            },
        ])
    }

    /// Handcrafted calligraphic vector "Thank you" in a 260x72 coordinate space.
    pub fn thank_you() -> Self {
        let seg = |p0, p1, p2, p3, lift| CubicBezierSegment {
            p0,
            p1,
            p2,
            p3,
            lift,
        };
        Self::new(vec![
            // T crossbar + stem
            seg([12.0, 18.0], [28.0, 13.0], [44.0, 14.0], [56.0, 16.0], true),
            seg([34.0, 15.0], [32.0, 29.0], [29.0, 44.0], [26.0, 56.0], true),
            // h
            seg([44.0, 56.0], [48.0, 40.0], [52.0, 22.0], [56.0, 16.0], true),
            seg([56.0, 16.0], [51.0, 32.0], [48.0, 46.0], [47.0, 55.0], false),
            seg([48.0, 44.0], [54.0, 34.0], [63.0, 34.0], [64.0, 46.0], false),
            seg([64.0, 46.0], [64.0, 54.0], [69.0, 56.0], [74.0, 51.0], false),
            // a
            seg([90.0, 39.0], [80.0, 33.0], [72.0, 43.0], [74.0, 52.0], true),
            seg([74.0, 52.0], [78.0, 57.0], [87.0, 52.0], [90.0, 41.0], false),
            seg([90.0, 41.0], [89.0, 51.0], [92.0, 56.0], [97.0, 51.0], false),
            // n
            seg([97.0, 51.0], [100.0, 42.0], [102.0, 36.0], [104.0, 54.0], false),
            seg([103.0, 43.0], [109.0, 34.0], [116.0, 36.0], [117.0, 48.0], false),
            seg([117.0, 48.0], [117.0, 54.0], [122.0, 56.0], [126.0, 50.0], false),
            // k
            seg([126.0, 50.0], [131.0, 34.0], [135.0, 20.0], [136.0, 16.0], false),
            seg([136.0, 16.0], [133.0, 32.0], [130.0, 46.0], [129.0, 55.0], false),
            seg([132.0, 45.0], [139.0, 36.0], [145.0, 35.0], [135.0, 44.0], false),
            seg([135.0, 44.0], [139.0, 50.0], [143.0, 56.0], [150.0, 52.0], false),
            // y
            seg([166.0, 37.0], [167.0, 48.0], [171.0, 56.0], [178.0, 49.0], true),
            seg([182.0, 37.0], [179.0, 52.0], [174.0, 68.0], [164.0, 68.0], false),
            seg([164.0, 68.0], [159.0, 67.0], [166.0, 58.0], [184.0, 49.0], false),
            // o
            seg([198.0, 38.0], [188.0, 38.0], [186.0, 53.0], [195.0, 54.0], true),
            seg([195.0, 54.0], [205.0, 55.0], [207.0, 39.0], [198.0, 38.0], false),
            // u
            seg([212.0, 38.0], [211.0, 50.0], [216.0, 56.0], [224.0, 49.0], true),
            seg([226.0, 38.0], [225.0, 48.0], [228.0, 56.0], [238.0, 51.0], false),
        ])
    }
}

fn lerp2(a: [f32; 2], b: [f32; 2], t: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
