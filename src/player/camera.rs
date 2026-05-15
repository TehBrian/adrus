use glam::{Mat4, Vec3};

pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

pub struct FpsCamera {
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

impl FpsCamera {
    pub fn new(position: Vec3) -> Self {
        Self { position, yaw: 0.0, pitch: 0.0 }
    }

    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(cy * cp, sp, sy * cp).normalize()
    }

    pub fn right(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        Vec3::new(-sy, 0.0, cy).normalize()
    }

    pub fn view_matrix(&self) -> Mat4 {
        let forward = self.forward();
        Mat4::look_at_rh(self.position, self.position + forward, Vec3::Y)
    }

    pub fn proj_matrix(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh(70_f32.to_radians(), aspect, 0.05, 1000.0)
    }

    pub fn ray(&self) -> Ray {
        Ray { origin: self.position, direction: self.forward() }
    }
}
