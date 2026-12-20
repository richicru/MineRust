//! Volumen de bloques 3D (x rápido, luego z, luego y) y utilidades comunes.

use crate::blocks::AIR;

#[derive(Clone, Debug)]
pub struct Volume {
    pub sx: usize,
    pub sy: usize,
    pub sz: usize,
    /// Índice: x + sx * (z + sz * y)
    pub blocks: Vec<u8>,
}

impl Volume {
    pub fn new(sx: usize, sy: usize, sz: usize) -> Self {
        Volume {
            sx,
            sy,
            sz,
            blocks: vec![AIR; sx * sy * sz],
        }
    }

    #[inline]
    pub fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        x + self.sx * (z + self.sz * y)
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> u8 {
        if x >= self.sx || y >= self.sy || z >= self.sz {
            return AIR;
        }
        self.blocks[self.idx(x, y, z)]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, z: usize, block: u8) {
        if x < self.sx && y < self.sy && z < self.sz {
            let i = self.idx(x, y, z);
            self.blocks[i] = block;
        }
    }

    pub fn non_air(&self) -> usize {
        self.blocks.iter().filter(|&&b| b != AIR).count()
    }

    #[allow(dead_code)]
    pub fn histogram(&self) -> Vec<(u8, usize)> {
        let mut counts = [0usize; 256];
        for &b in &self.blocks {
            if b != AIR {
                counts[b as usize] += 1;
            }
        }
        let mut out: Vec<(u8, usize)> = counts
            .iter()
            .enumerate()
            .filter(|(_, &n)| n > 0)
            .map(|(id, &n)| (id as u8, n))
            .collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        out
    }

    /// Recorta un volumen a la caja no vacía (para estructuras importadas).
    pub fn trimmed(&self) -> (Volume, (usize, usize, usize)) {
        let mut min = (usize::MAX, usize::MAX, usize::MAX);
        let mut max = (0usize, 0usize, 0usize);
        let mut any = false;
        for y in 0..self.sy {
            for z in 0..self.sz {
                for x in 0..self.sx {
                    if self.get(x, y, z) != AIR {
                        any = true;
                        min.0 = min.0.min(x);
                        min.1 = min.1.min(y);
                        min.2 = min.2.min(z);
                        max.0 = max.0.max(x);
                        max.1 = max.1.max(y);
                        max.2 = max.2.max(z);
                    }
                }
            }
        }
        if !any {
            return (Volume::new(1, 1, 1), (0, 0, 0));
        }
        let sx = max.0 - min.0 + 1;
        let sy = max.1 - min.1 + 1;
        let sz = max.2 - min.2 + 1;
        let mut out = Volume::new(sx, sy, sz);
        for y in 0..sy {
            for z in 0..sz {
                for x in 0..sx {
                    let b = self.get(min.0 + x, min.1 + y, min.2 + z);
                    if b != AIR {
                        out.set(x, y, z, b);
                    }
                }
            }
        }
        (out, min)
    }

    /// Elimina componentes conexas (6 vecinos) menores que `min_size`.
    pub fn remove_small_components(&mut self, min_size: usize) -> usize {
        let n = self.blocks.len();
        let mut seen = vec![false; n];
        let mut visited = vec![0usize; 0];
        let _ = &mut visited;
        let mut remove = Vec::new();
        let mut stack = Vec::new();
        let mut comp = Vec::new();
        for start in 0..n {
            if self.blocks[start] == AIR || seen[start] {
                continue;
            }
            seen[start] = true;
            stack.clear();
            comp.clear();
            stack.push(start);
            while let Some(i) = stack.pop() {
                comp.push(i);
                let y = i / (self.sx * self.sz);
                let rem = i % (self.sx * self.sz);
                let z = rem / self.sx;
                let x = rem % self.sx;
                let mut push = |xx: i32, yy: i32, zz: i32| {
                    if xx < 0
                        || yy < 0
                        || zz < 0
                        || xx >= self.sx as i32
                        || yy >= self.sy as i32
                        || zz >= self.sz as i32
                    {
                        return;
                    }
                    let ni = self.idx(xx as usize, yy as usize, zz as usize);
                    if self.blocks[ni] != AIR && !seen[ni] {
                        seen[ni] = true;
                        stack.push(ni);
                    }
                };
                push(x as i32 + 1, y as i32, z as i32);
                push(x as i32 - 1, y as i32, z as i32);
                push(x as i32, y as i32 + 1, z as i32);
                push(x as i32, y as i32 - 1, z as i32);
                push(x as i32, y as i32, z as i32 + 1);
                push(x as i32, y as i32, z as i32 - 1);
            }
            if comp.len() < min_size {
                remove.extend_from_slice(&comp);
            }
        }
        for &i in &remove {
            self.blocks[i] = AIR;
        }
        remove.len()
    }

    /// Rellena cavidades interiores (sólido): todo AIR no alcanzable desde
    /// el exterior por 6 vecinos se convierte en `fill_block`.
    pub fn fill_interior(&mut self, fill_block: u8) -> usize {
        let n = self.blocks.len();
        let mut exterior = vec![false; n];
        let mut queue = std::collections::VecDeque::new();
        let sx = self.sx;
        let sy = self.sy;
        let sz = self.sz;
        let mut seed = |x: usize, y: usize, z: usize, q: &mut std::collections::VecDeque<usize>| {
            let i = x + sx * (z + sz * y);
            if !exterior[i] && self.blocks[i] == AIR {
                exterior[i] = true;
                q.push_back(i);
            }
        };
        for x in 0..sx {
            for z in 0..sz {
                seed(x, 0, z, &mut queue);
                seed(x, sy - 1, z, &mut queue);
            }
        }
        for z in 0..sz {
            for y in 0..sy {
                seed(0, y, z, &mut queue);
                seed(sx - 1, y, z, &mut queue);
            }
        }
        for x in 0..sx {
            for y in 0..sy {
                seed(x, y, 0, &mut queue);
                seed(x, y, sz - 1, &mut queue);
            }
        }
        while let Some(i) = queue.pop_front() {
            let y = i / (sx * sz);
            let rem = i % (sx * sz);
            let z = rem / sx;
            let x = rem % sx;
            let mut visit = |xx: i32, yy: i32, zz: i32| {
                if xx < 0
                    || yy < 0
                    || zz < 0
                    || xx >= sx as i32
                    || yy >= sy as i32
                    || zz >= sz as i32
                {
                    return;
                }
                let ni = xx as usize + sx * (zz as usize + sz * yy as usize);
                if !exterior[ni] && self.blocks[ni] == AIR {
                    exterior[ni] = true;
                    queue.push_back(ni);
                }
            };
            visit(x as i32 + 1, y as i32, z as i32);
            visit(x as i32 - 1, y as i32, z as i32);
            visit(x as i32, y as i32 + 1, z as i32);
            visit(x as i32, y as i32 - 1, z as i32);
            visit(x as i32, y as i32, z as i32 + 1);
            visit(x as i32, y as i32, z as i32 - 1);
        }
        let mut filled = 0usize;
        for i in 0..n {
            if self.blocks[i] == AIR && !exterior[i] {
                self.blocks[i] = fill_block;
                filled += 1;
            }
        }
        filled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_solid_cleanup_and_trim() {
        let mut v = Volume::new(5, 5, 5);
        for y in 0..5 {
            for z in 0..5 {
                for x in 0..=4 {
                    if x == 0 || x == 4 || y == 0 || y == 4 || z == 0 || z == 4 {
                        v.set(x, y, z, 1);
                    }
                }
            }
        }
        assert_eq!(v.non_air(), 98);
        let filled = v.fill_interior(2);
        assert_eq!(filled, 27);
        assert_eq!(v.get(2, 2, 2), 2);
        // Componentes: 2 bloques sueltos se eliminan (umbral 4); un
        // grupo de 4 conectados permanece.
        let mut v2 = Volume::new(8, 8, 8);
        v2.set(0, 0, 0, 1);
        v2.set(3, 3, 3, 1);
        for x in 5..=7 { v2.set(x, 7, 7, 1); }
        v2.set(5, 6, 7, 1);
        assert_eq!(v2.remove_small_components(4), 2);
        assert_eq!(v2.get(0, 0, 0), AIR);
        assert_eq!(v2.get(3, 3, 3), AIR);
        assert_eq!(v2.get(6, 7, 7), 1);
        let mut one = Volume::new(4, 4, 4);
        one.set(2, 1, 3, 1);
        let (t, off) = one.trimmed();
        assert_eq!((t.sx, t.sy, t.sz), (1, 1, 1));
        assert_eq!(off, (2, 1, 3));
    }
}
