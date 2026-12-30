//! File stéréo sans verrou, un producteur et un consommateur.
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::*};

pub struct Ring {
    buf: Box<[AtomicU32]>,
    mask: usize,
    w: AtomicUsize,
    r: AtomicUsize,
}

impl Ring {
    /// `frames` doit être une puissance de deux.
    pub fn new(frames: usize) -> Self {
        assert!(frames.is_power_of_two());
        Ring {
            // Mémoire à zéro donnée par le système : une file qui ne sert pas n'occupe rien.
            buf: unsafe { let l = std::alloc::Layout::array::<AtomicU32>(frames * 2).unwrap(); let p = std::alloc::alloc_zeroed(l) as *mut AtomicU32; if p.is_null() { std::alloc::handle_alloc_error(l) } Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, frames * 2)) },
            mask: frames - 1,
            w: AtomicUsize::new(0),
            r: AtomicUsize::new(0),
        }
    }
    pub fn capacity(&self) -> usize {
        self.mask + 1
    }
    pub fn len(&self) -> usize {
        let r = self.r.load(Acquire);
        let w = self.w.load(Acquire);
        w.wrapping_sub(r).min(self.capacity())
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Côté producteur. Renvoie le nombre de trames écrites (le surplus est abandonné).
    pub fn push(&self, data: &[f32]) -> usize {
        let w = self.w.load(Relaxed);
        let free = self.capacity() - w.wrapping_sub(self.r.load(Acquire)).min(self.capacity());
        let n = (data.len() / 2).min(free);
        for i in 0..n {
            let p = (w.wrapping_add(i) & self.mask) * 2;
            self.buf[p].store(data[i * 2].to_bits(), Relaxed);
            self.buf[p + 1].store(data[i * 2 + 1].to_bits(), Relaxed);
        }
        self.w.store(w.wrapping_add(n), Release);
        n
    }
    pub fn push_silence(&self, frames: usize) {
        const Z: [f32; 128] = [0.0; 128];
        let mut left = frames;
        while left > 0 {
            let n = left.min(64);
            if self.push(&Z[..n * 2]) == 0 {
                break;
            }
            left -= n;
        }
    }
    /// Côté consommateur. Renvoie le nombre de trames lues.
    pub fn pop(&self, out: &mut [f32]) -> usize {
        let r = self.r.load(Relaxed);
        let avail = self.w.load(Acquire).wrapping_sub(r).min(self.capacity());
        let n = (out.len() / 2).min(avail);
        for i in 0..n {
            let p = (r.wrapping_add(i) & self.mask) * 2;
            out[i * 2] = f32::from_bits(self.buf[p].load(Relaxed));
            out[i * 2 + 1] = f32::from_bits(self.buf[p + 1].load(Relaxed));
        }
        self.r.store(r.wrapping_add(n), Release);
        n
    }
    /// Côté consommateur : saute `frames` trames.
    pub fn skip(&self, frames: usize) {
        let r = self.r.load(Relaxed);
        let avail = self.w.load(Acquire).wrapping_sub(r).min(self.capacity());
        self.r.store(r.wrapping_add(frames.min(avail)), Release);
    }
    pub fn clear(&self) {
        self.skip(usize::MAX);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concurrent_order_is_kept() {
        let ring = std::sync::Arc::new(Ring::new(256));
        let p = ring.clone();
        let t = std::thread::spawn(move || {
            let mut n = 0u32;
            while n < 200_000 {
                if p.push(&[n as f32, -(n as f32)]) == 1 {
                    n += 1;
                } else {
                    std::thread::yield_now();
                }
            }
        });
        let mut want = 0u32;
        let mut out = [0.0; 64];
        while want < 200_000 {
            let n = ring.pop(&mut out);
            for i in 0..n {
                assert_eq!(out[i * 2], want as f32);
                assert_eq!(out[i * 2 + 1], -(want as f32));
                want += 1;
            }
        }
        t.join().unwrap();
    }
}
