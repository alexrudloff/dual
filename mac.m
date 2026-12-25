// Loaded into QEMU by ./dual: macOS slows a program down to a quarter once its window is out of sight, and with it every agent.
#import <Foundation/Foundation.h>
static id activity;
__attribute__((constructor)) static void awake(void) {
  activity = [[[NSProcessInfo processInfo] beginActivityWithOptions:NSActivityUserInitiatedAllowingIdleSystemSleep | NSActivityLatencyCritical reason:@"agents at work"] retain];
}

// The guest reports pages it no longer uses. QEMU gives them up in Linux's way, which macOS takes as a hint and keeps them; and as long as
// the VM has them mapped it keeps them anyway. While they are reported nobody in the guest touches them, so they can leave the VM for a moment.
#include <Hypervisor/Hypervisor.h>
#include <sys/mman.h>
#define INSTEAD(of, with) __attribute__((used, section("__DATA,__interpose"))) static const void *swap_##of[2] = { (const void *)with, (const void *)of };
static char *ram; static size_t size; static hv_ipa_t place; static hv_memory_flags_t flags;
static hv_return_t map(void *at, hv_ipa_t to, size_t n, hv_memory_flags_t f) {
  hv_return_t r = hv_vm_map(at, to, n, f);
  if (r == HV_SUCCESS && n > size) { ram = at; size = n; place = to; flags = f; }
  return r;
}
static int give(void *at, size_t n, int how) {
  size_t off = (char *)at - ram;
  if (how != MADV_DONTNEED || !ram || (char *)at < ram || off + n > size || (off | n) & 16383) return madvise(at, n, how);
  if (hv_vm_unmap(place + off, n) != HV_SUCCESS) return 0;
  int r = madvise(at, n, MADV_FREE_REUSABLE);
  // Without it the guest would stop at the first touch, so say so here rather than there.
  if (hv_vm_map(at, place + off, n, flags) != HV_SUCCESS) { fputs("the VM lost a piece of its memory\n", stderr); abort(); }
  return r;
}
INSTEAD(hv_vm_map, map)
INSTEAD(madvise, give)
