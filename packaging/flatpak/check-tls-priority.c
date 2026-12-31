// SPDX-License-Identifier: MIT
// Exits 0 if the runtime's GnuTLS is recent enough and accepts the priority string.
#include <gnutls/gnutls.h>

int main(int argc, char **argv)
{
    gnutls_priority_t priority;
    if (argc != 2 || !gnutls_check_version("3.8.14"))
        return 1;
    return gnutls_priority_init(&priority, argv[1], NULL) != GNUTLS_E_SUCCESS;
}
