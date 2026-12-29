// Small subset of pthreads used by Kirinki's worker pool on Windows.
#pragma once
#include <condition_variable>
#include <mutex>
#include <thread>

using pthread_t = std::thread*;
using pthread_mutex_t = std::mutex;
using pthread_cond_t = std::condition_variable;

inline int pthread_create(pthread_t* t, void*, void* (*fn)(void*), void* arg) noexcept {
    try {
        *t = new std::thread(fn, arg);
        return 0;
    } catch (...) {
        return -1; // The pool continues with the workers already started.
    }
}
inline void pthread_join(pthread_t t, void*) { t->join(); delete t; }
inline void pthread_mutex_init(pthread_mutex_t*, void*) {}
inline void pthread_mutex_destroy(pthread_mutex_t*) {}
inline void pthread_mutex_lock(pthread_mutex_t* m) { m->lock(); }
inline void pthread_mutex_unlock(pthread_mutex_t* m) { m->unlock(); }
inline void pthread_cond_init(pthread_cond_t*, void*) {}
inline void pthread_cond_destroy(pthread_cond_t*) {}
inline void pthread_cond_broadcast(pthread_cond_t* c) { c->notify_all(); }
inline void pthread_cond_signal(pthread_cond_t* c) { c->notify_one(); }
inline void pthread_cond_wait(pthread_cond_t* c, pthread_mutex_t* m) {
    std::unique_lock<std::mutex> lock(*m, std::adopt_lock);
    c->wait(lock);
    lock.release();
}
