#include <stdlib.h>
#include <string.h>
#include <unistd.h>

struct message { int style; const char *text; };
struct response { char *text; int code; };
struct conversation { int (*reply)(int, const struct message **, struct response **, void *); void *data; };
struct handle { const struct conversation *talk; };

int pam_start(const char *service, const char *user, const struct conversation *talk, void **out) {
    struct handle *h = malloc(sizeof *h);
    h->talk = talk;
    *out = h;
    return 0;
}

int pam_authenticate(void *raw, int flags) {
    struct handle *h = raw;
    struct message ask = {1, "Password: "};
    const struct message *asked = &ask;
    struct response *got = NULL;
    if (h->talk->reply(1, &asked, &got, h->talk->data) != 0 || !got) return 19;
    int right = got->text && strcmp(got->text, "mo-cua") == 0;
    free(got->text);
    free(got);
    usleep(400000);
    return right ? 0 : 7;
}

int pam_acct_mgmt(void *h, int flags) { return 0; }
int pam_end(void *h, int status) { free(h); return 0; }
