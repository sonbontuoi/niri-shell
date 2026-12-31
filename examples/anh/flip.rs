impl Swing {
    pub fn open(&mut self) {
        self.from = self.pose();
        self.closing = false;
        self.time = 0.0;
    }

    pub fn step(&mut self, dt: f32) -> bool {
        self.time += dt;
        !self.at_rest()
    }
}
