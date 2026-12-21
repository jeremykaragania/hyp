use core::cell::UnsafeCell;
use core::mem::MaybeUninit;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicU8, Ordering};

unsafe extern "C" {
    fn spinlock_lock(locked: *mut u32);
    fn spinlock_unlock(locked: *mut u32);
}

#[repr(C)]
pub struct Spinlock<T> {
    // NOTE: `data` must be the first field.
    data: UnsafeCell<T>,
    locked: UnsafeCell<u32>,
}

unsafe impl<T: Send> Sync for Spinlock<T> {}
unsafe impl<T: Send> Send for Spinlock<T> {}

impl<T> Spinlock<T> {
    pub const fn new(data: T) -> Self {
        Self {
            locked: UnsafeCell::new(0),
            data: UnsafeCell::new(data),
        }
    }

    pub fn lock(&self) -> SpinlockGuard<'_, T> {
        unsafe { spinlock_lock(self.locked.get()) }
        SpinlockGuard { lock: self }
    }

    fn unlock(&self) {
        unsafe { spinlock_unlock(self.locked.get()) }
    }
}

pub struct SpinlockGuard<'a, T> {
    lock: &'a Spinlock<T>,
}

impl<T> Deref for SpinlockGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        unsafe { &*self.lock.data.get() }
    }
}

impl<T> DerefMut for SpinlockGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T> Drop for SpinlockGuard<'_, T> {
    fn drop(&mut self) {
        self.lock.unlock();
    }
}

#[repr(u8)]
enum OnceLockState {
    Uninit,
    Init,
    Ready,
}

pub struct OnceLock<T> {
    data: UnsafeCell<MaybeUninit<T>>,
    state: AtomicU8,
}

unsafe impl<T: Send> Sync for OnceLock<T> {}
unsafe impl<T: Send> Send for OnceLock<T> {}

impl<T> OnceLock<T> {
    pub const fn new() -> Self {
        Self {
            data: UnsafeCell::new(MaybeUninit::uninit()),
            state: AtomicU8::new(OnceLockState::Uninit as u8),
        }
    }

    pub fn get(&self) -> Option<&T> {
        if self.state.load(Ordering::Acquire) == OnceLockState::Ready as u8 {
            Some(unsafe { (*self.data.get()).assume_init_ref() })
        } else {
            None
        }
    }

    pub fn set(&self, value: T) -> Result<(), ()> {
        if self
            .state
            .compare_exchange(
                OnceLockState::Uninit as u8,
                OnceLockState::Init as u8,
                Ordering::Acquire,
                Ordering::Acquire,
            )
            .is_err()
        {
            return Err(());
        }
        unsafe {
            (*self.data.get()).write(value);
        }
        self.state
            .store(OnceLockState::Ready as u8, Ordering::Release);
        Ok(())
    }

    pub fn get_or_init<F>(&self, f: F) -> &T
    where
        F: FnOnce() -> T,
    {
        if let Some(value) = self.get() {
            return value;
        }

        match self.state.compare_exchange(
            OnceLockState::Uninit as u8,
            OnceLockState::Init as u8,
            Ordering::Acquire,
            Ordering::Acquire,
        ) {
            Ok(_) => {
                let value = f();
                unsafe {
                    (*self.data.get()).write(value);
                }
                self.state
                    .store(OnceLockState::Ready as u8, Ordering::Release);
                unsafe { (*self.data.get()).assume_init_ref() }
            }
            Err(_) => {
                while self.state.load(Ordering::Acquire) != OnceLockState::Ready as u8 {
                    core::hint::spin_loop();
                }
                unsafe { (*self.data.get()).assume_init_ref() }
            }
        }
    }
}
