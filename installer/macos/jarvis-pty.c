// jarvis-pty: runs a program in a pseudo-terminal and relays it over stdin and stdout (App Code, #549).
//   jarvis-pty <cols> <rows> <program> [arguments]
// stdin takes frames: one letter, the length (4 bytes, little endian), the content. "i" = what is typed,
// "r" = the new size (cols and rows, 2 bytes each, little endian). stdout is the terminal's output, as it is.
// When stdin closes, Jarvis is gone: the program is stopped. Exits with the program's own code.
// Used on macOS; it builds on Linux too (cc jarvis-pty.c -lutil), which is how test/code-terminal.js can try it.
#include <errno.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/wait.h>
#include <termios.h>
#include <unistd.h>
#ifdef __APPLE__
#include <util.h>
#else
#include <pty.h>
#endif
#include <fcntl.h>

#define MAX_FRAME (4u * 1024 * 1024)

static uint8_t *in = NULL, *typed = NULL;   // frames being read, then what is still to be typed
static size_t in_len = 0, in_cap = 0, typed_len = 0, typed_cap = 0;

static void push(uint8_t **buf, size_t *len, size_t *cap, const uint8_t *data, size_t n) {
  if (*len + n > *cap) {
    *cap = (*len + n) * 2;
    *buf = realloc(*buf, *cap);
    if (!*buf) _exit(70);
  }
  memcpy(*buf + *len, data, n);
  *len += n;
}

static void frames(int master, pid_t pid) {
  size_t at = 0;
  while (in_len - at >= 5) {
    uint8_t *f = in + at;
    uint32_t n = f[1] | (uint32_t)f[2] << 8 | (uint32_t)f[3] << 16 | (uint32_t)f[4] << 24;
    if (n > MAX_FRAME) _exit(65);
    if (in_len - at - 5 < n) break;
    if (f[0] == 'i') push(&typed, &typed_len, &typed_cap, f + 5, n);
    if (f[0] == 'r' && n == 4) {
      struct winsize w = { .ws_col = f[5] | f[6] << 8, .ws_row = f[7] | f[8] << 8 };
      ioctl(master, TIOCSWINSZ, &w);
      (void)pid;   // the kernel tells the program (SIGWINCH)
    }
    at += 5 + n;
  }
  memmove(in, in + at, in_len - at);
  in_len -= at;
}

static int write_all(int fd, const uint8_t *b, size_t n) {
  while (n) {
    ssize_t w = write(fd, b, n);
    if (w < 0 && errno == EINTR) continue;
    if (w < 0 && errno == EAGAIN) { struct pollfd p = { fd, POLLOUT, 0 }; poll(&p, 1, 1000); continue; }
    if (w <= 0) return -1;
    b += w; n -= (size_t)w;
  }
  return 0;
}

int main(int argc, char **argv) {
  if (argc < 4) { fprintf(stderr, "usage: jarvis-pty <cols> <rows> <program> [arguments]\n"); return 64; }
  struct winsize size = { .ws_col = (unsigned short)atoi(argv[1]), .ws_row = (unsigned short)atoi(argv[2]) };
  int master;
  signal(SIGPIPE, SIG_IGN);
  pid_t pid = forkpty(&master, NULL, NULL, &size);
  if (pid < 0) { perror("forkpty"); return 71; }
  if (pid == 0) {
    signal(SIGPIPE, SIG_DFL);
    execvp(argv[3], argv + 3);
    perror(argv[3]);
    _exit(127);
  }
  fcntl(master, F_SETFL, fcntl(master, F_GETFL) | O_NONBLOCK);
  uint8_t b[65536];
  int gone = 0;
  for (;;) {
    struct pollfd p[2] = { { master, POLLIN | (typed_len ? POLLOUT : 0), 0 }, { 0, POLLIN, 0 } };
    if (poll(p, 2, -1) < 0) { if (errno == EINTR) continue; break; }
    if (p[0].revents & (POLLIN | POLLHUP | POLLERR)) {
      ssize_t n = read(master, b, sizeof b);
      if (n > 0) { if (write_all(1, b, (size_t)n) < 0) { gone = 1; break; } }
      else if (n == 0 || (errno != EAGAIN && errno != EINTR)) break;   // the program closed its terminal
    }
    if ((p[0].revents & POLLOUT) && typed_len) {
      ssize_t n = write(master, typed, typed_len);
      if (n > 0) { memmove(typed, typed + n, typed_len - (size_t)n); typed_len -= (size_t)n; }
    }
    if (p[1].revents & (POLLIN | POLLHUP | POLLERR)) {
      ssize_t n = read(0, b, sizeof b);
      if (n > 0) { push(&in, &in_len, &in_cap, b, (size_t)n); frames(master, pid); }
      else if (n == 0 || errno != EINTR) { gone = 1; break; }
    }
  }
  int status = 0;
  if (gone) {
    kill(-pid, SIGHUP);
    close(master);
    for (int i = 0; i < 20; i++) { if (waitpid(pid, &status, WNOHANG) == pid) return 129; usleep(100000); }
    kill(-pid, SIGKILL);
  }
  while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}
  return WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
}
