// kidwatch: start a command, then poll its direct children every ~1 ms and print each distinct child once.
// usage: kidwatch <seconds> -- <command> [args...]    (the command is killed when the time is up)
#include <libproc.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static double now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000.0 + t.tv_nsec / 1e6;
}

int main(int argc, char **argv) {
    if (argc < 4 || strcmp(argv[2], "--") != 0) { fprintf(stderr, "usage: kidwatch <seconds> -- cmd args\n"); return 2; }
    double limit_ms = atof(argv[1]) * 1000.0;
    pid_t pid = fork();
    if (pid == 0) { execv(argv[3], &argv[3]); _exit(127); }   // child: become the command
    double t0 = now_ms();
    pid_t seen[256]; char name[256][64]; double first[256]; int nseen = 0;
    while (now_ms() - t0 < limit_ms) {
        pid_t kids[64];
        memset(kids, 0, sizeof kids);
        proc_listchildpids(pid, kids, sizeof kids);   // direct children of the command, same user: no root needed
        int n = 0;                                    // the return value is a count or a byte size by macOS version: count the filled slots
        while (n < 64 && kids[n] > 0) n++;
        for (int i = 0; i < n; i++) {
            int idx = -1;
            for (int j = 0; j < nseen; j++) if (seen[j] == kids[i]) idx = j;
            if (idx < 0 && nseen < 256) {
                idx = nseen++;
                seen[idx] = kids[i]; first[idx] = now_ms() - t0; name[idx][0] = 0;
            }
            if (idx < 0) continue;
            char path[PROC_PIDPATHINFO_MAXSIZE] = "?";
            if (proc_pidpath(kids[i], path, sizeof path) <= 0) continue;
            const char *base = strrchr(path, '/') ? strrchr(path, '/') + 1 : path;
            if (strncmp(name[idx], base, 63) != 0) {            // print the first sight and every change (the exec)
                strncpy(name[idx], base, 63); name[idx][63] = 0;
                printf("child pid=%d first seen +%.0f ms, now +%.0f ms: %s\n", kids[i], first[idx], now_ms() - t0, path);
            }
        }
        usleep(1000);
    }
    printf("children_seen=%d watched_ms=%.0f\n", nseen, now_ms() - t0);
    kill(pid, SIGTERM);
    int st; waitpid(pid, &st, 0);
    return 0;
}
