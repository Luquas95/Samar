// vptr: virtuální ukazatel pro ruční test GUI v headless Swayi (wlr-virtual-pointer-unstable-v1).
// Akce po sobě: m X Y (absolutní pohyb), c [n] (n kliků levým), r (klik pravým), d / u (stisk / puštění levého),
// s N (N kroků kolečka, záporné nahoru), w MS (čekání). Rozměr výstupu VP_W a VP_H (výchozí 1600×1000).
// Pauza po každé akci VP_GAP ms (výchozí 30; pro měření snímků při tažení např. 4).
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <time.h>
#include <linux/input-event-codes.h>
#include <wayland-client.h>
#include "vp.h"
static struct wl_seat *seat; static struct zwlr_virtual_pointer_manager_v1 *mgr;
static void g(void *d, struct wl_registry *r, uint32_t n, const char *i, uint32_t v) {
  if (!strcmp(i, wl_seat_interface.name)) seat = wl_registry_bind(r, n, &wl_seat_interface, 1);
  else if (!strcmp(i, zwlr_virtual_pointer_manager_v1_interface.name)) mgr = wl_registry_bind(r, n, &zwlr_virtual_pointer_manager_v1_interface, 1);
}
static void gr(void *d, struct wl_registry *r, uint32_t n) {}
static const struct wl_registry_listener rl = {g, gr};
static uint32_t ms(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1000+t.tv_nsec/1000000;}
int main(int argc, char **argv) {
  struct wl_display *dp = wl_display_connect(NULL); if (!dp) return 1;
  struct wl_registry *r = wl_display_get_registry(dp); wl_registry_add_listener(r, &rl, NULL); wl_display_roundtrip(dp);
  if (!mgr) { fprintf(stderr, "no virtual pointer manager\n"); return 1; }
  struct zwlr_virtual_pointer_v1 *p = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(mgr, seat);
  wl_display_roundtrip(dp); usleep(100000);
  int gap = getenv("VP_GAP") ? atoi(getenv("VP_GAP")) * 1000 : 30000;
  int W = atoi(getenv("VP_W") ? getenv("VP_W") : "1600"), H = atoi(getenv("VP_H") ? getenv("VP_H") : "1000");
  for (int i = 1; i < argc; i++) {
    char *a = argv[i];
    if (!strcmp(a, "m")) { int x = atoi(argv[++i]), y = atoi(argv[++i]);
      zwlr_virtual_pointer_v1_motion_absolute(p, ms(), x, y, W, H); zwlr_virtual_pointer_v1_frame(p); }
    else if (!strcmp(a, "d") || !strcmp(a, "u")) {
      zwlr_virtual_pointer_v1_button(p, ms(), BTN_LEFT, a[0]=='d'); zwlr_virtual_pointer_v1_frame(p); }
    else if (!strcmp(a, "c")) { int n = (i+1<argc && argv[i+1][0]>='0' && argv[i+1][0]<='9') ? atoi(argv[++i]) : 1;
      for (int k = 0; k < n; k++) { zwlr_virtual_pointer_v1_button(p, ms(), BTN_LEFT, 1); zwlr_virtual_pointer_v1_frame(p);
        wl_display_flush(dp); usleep(40000);
        zwlr_virtual_pointer_v1_button(p, ms(), BTN_LEFT, 0); zwlr_virtual_pointer_v1_frame(p); wl_display_flush(dp); usleep(60000); } }
    else if (!strcmp(a, "r")) { zwlr_virtual_pointer_v1_button(p, ms(), BTN_RIGHT, 1); zwlr_virtual_pointer_v1_frame(p);
      wl_display_flush(dp); usleep(40000);
      zwlr_virtual_pointer_v1_button(p, ms(), BTN_RIGHT, 0); zwlr_virtual_pointer_v1_frame(p); }
    else if (!strcmp(a, "s")) { int n = atoi(argv[++i]); int s = n < 0 ? -1 : 1; n = abs(n);
      for (int k = 0; k < n; k++) { zwlr_virtual_pointer_v1_axis_source(p, 0);
        zwlr_virtual_pointer_v1_axis_discrete(p, ms(), 0, wl_fixed_from_int(15*s), s);
        zwlr_virtual_pointer_v1_frame(p); wl_display_flush(dp); usleep(30000); } }
    else if (!strcmp(a, "w")) { wl_display_flush(dp); usleep(atoi(argv[++i]) * 1000); continue; }
    wl_display_flush(dp); usleep(gap);
  }
  wl_display_roundtrip(dp); usleep(100000);
  zwlr_virtual_pointer_v1_destroy(p); wl_display_roundtrip(dp); wl_display_disconnect(dp); return 0;
}
