#include "Rts.h"
#include "RtsUtils.h"
#include "LinkerInternals.h"
#include "GetEnv.h"
#include "InitFini.h"

#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH)
GHC_STATIC_ASSERT(sizeof(struct InitFiniList) == 24 &&
                  offsetof(struct InitFiniList, section) == 0 &&
                  offsetof(struct InitFiniList, priority) == 8 &&
                  offsetof(struct InitFiniList, kind) == 12 &&
                  offsetof(struct InitFiniList, next) == 16,
                  "Rust initializer list layout");
GHC_STATIC_ASSERT(sizeof(init_t) == sizeof(uintptr_t) &&
                  sizeof(fini_t) == sizeof(uintptr_t) &&
                  INITFINI_INIT == 0 && INITFINI_FINI == 1 &&
                  INITFINI_CTORS == 2 && INITFINI_DTORS == 3 &&
                  INITFINI_INIT_ARRAY == 4 && INITFINI_FINI_ARRAY == 5,
                  "Rust initializer callback ABI");
RTS_PRIVATE void ghc_rust_add_init_fini(struct InitFiniList **head,
                                       Section *section,
                                       enum InitFiniKind kind,
                                       uint32_t priority);
RTS_PRIVATE void ghc_rust_free_init_fini_list(struct InitFiniList *slist);
RTS_PRIVATE void ghc_rust_sort_init_fini_list(struct InitFiniList **head,
                                               bool increasing);
RTS_PRIVATE int ghc_rust_run_init_fini(const struct InitFiniList *head,
                                       int argc, char **argv, char **envv,
                                       size_t start_offset, size_t size_offset);
#endif

/*
 * Note [Initializers and finalizers (PEi386/ELF)]
 * ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
 * Most ABIs allow an object to define initializers and finalizers to be run
 * at load/unload time, respectively. These are represented in two ways:
 *
 *  - a `.init`/`.fini` section which contains a function of type init_t which
 *    is to be executed during initialization/finalization.
 *
 *  - `.ctors`/`.dtors` sections; these contain an array of pointers to
 *    `init_t`/`fini_t` functions, all of which should be executed at
 *    initialization/finalization time. The `.ctors` entries are run in reverse
 *    order. The list may end in a 0 or -1 sentinel value.
 *
 *  - `.init_array`/`.fini_array` sections; these contain an array
 *    of pointers to `init_t`/`fini_t` functions.
 *
 * Objects may contain multiple `.ctors`/`.dtors` and
 * `.init_array`/`.fini_array` sections, each optionally suffixed with an
 * 16-bit integer priority (e.g. `.init_array.1234`). Confusingly, `.ctors`
 * priorities and `.init_array` priorities have different orderings: `.ctors`
 * sections are run from high to low priority whereas `.init_array` sections
 * are run from low-to-high.
 *
 * Sections without a priority (e.g.  `.ctors`) are assumed to run last (that
 * is, are given a priority of 0xffff).
 * Sections with equal priorities keep their current list order.
 *
 * In general, we run finalizers in the reverse order of the associated
 * initializers. That is to say, e.g., .init_array entries are run from first
 * to last entry and therefore .fini_array entries are run from last-to-first.
 *
 * To determine the ordering among the various section types, we follow glibc's
 * model:
 *
 *  - first run .ctors (last entry to first entry)
 *  - then run .init_arrays (first-to-last)
 *
 * and on unload we run in opposite order:
 *
 *  - first run fini_arrays (first-to-last)
 *  - then run .dtors (last-to-first)
 *
 * For more about how the code generator emits initializers and finalizers see
 * Note [Initializers and finalizers in Cmm] in GHC.Cmm.InitFini.
 */

// Priority follows the init_array definition: initializers are run
// lowest-to-highest, finalizers run highest-to-lowest.
void addInitFini(struct InitFiniList **head, Section *section, enum InitFiniKind kind, uint32_t priority)
{
#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH)
    ghc_rust_add_init_fini(head, section, kind, priority);
#else
    struct InitFiniList *slist = stgMallocBytes(sizeof(struct InitFiniList), "addInitFini");
    slist->section = section;
    slist->kind = kind;
    slist->priority = priority;
    slist->next = *head;
    *head = slist;
#endif
}

enum SortOrder { INCREASING, DECREASING };

// Sort the initializer and finalizer list by priority.
static void sortInitFiniList(struct InitFiniList **slist, enum SortOrder order)
{
#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH)
    ghc_rust_sort_init_fini_list(slist, order == INCREASING);
#else
    // Bubble sort
    bool done = false;
    while (!done) {
        struct InitFiniList **last = slist;
        done = true;
        while (*last != NULL && (*last)->next != NULL) {
            struct InitFiniList *s0 = *last;
            struct InitFiniList *s1 = s0->next;
            bool flip = false;
            switch (order) {
                case INCREASING: flip = s0->priority > s1->priority; break;
                case DECREASING: flip = s0->priority < s1->priority; break;
            }
            if (flip) {
                s0->next = s1->next;
                s1->next = s0;
                *last = s1;
                done = false;
            } else {
                last = &s0->next;
            }
        }
    }
#endif
}

void freeInitFiniList(struct InitFiniList *slist)
{
#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH)
    ghc_rust_free_init_fini_list(slist);
#else
    while (slist != NULL) {
        struct InitFiniList *next = slist->next;
        stgFree(slist);
        slist = next;
    }
#endif
}

static bool runInitFini(struct InitFiniList **head)
{
    int argc, envc;
    char **argv, **envv;

    getProgArgv(&argc, &argv);
    getProgEnvv(&envc, &envv);

#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH)
    int status = ghc_rust_run_init_fini(*head, argc, argv, envv,
                                        offsetof(Section, start),
                                        offsetof(Section, size));
    CHECK(status != 2);
    if (status != 0) {
        barf("unknown InitFiniKind");
    }
#else
    for (struct InitFiniList *slist = *head;
           slist != NULL;
           slist = slist->next)
    {
        Section *section = slist->section;
        switch (slist->kind) {
        case INITFINI_INIT: {
            init_t *init = (init_t*)section->start;
            (*init)(argc, argv, envv);
            break;
        }
        case INITFINI_FINI: {
            fini_t *fini = (fini_t*)section->start;
            (*fini)();
            break;
        }
        case INITFINI_CTORS: {
            init_t *init_start = (init_t*)section->start;

            // ctors are run *backwards*!
            for (size_t i = section->size / sizeof(*init_start); i > 0; ) {
                init_t init = init_start[--i];
                if ((intptr_t)init == 0x0 || (intptr_t)init == -1) {
                    continue;
                }
                init(argc, argv, envv);
            }
            break;
        }
        case INITFINI_DTORS: {
            fini_t *fini_start = (fini_t*)section->start;
            for (size_t i = 0; i < section->size / sizeof(*fini_start); i++) {
                fini_t fini = fini_start[i];
                if ((intptr_t)fini == 0x0 || (intptr_t)fini == -1) {
                    continue;
                }
                fini();
            }
            break;
        }
        case INITFINI_INIT_ARRAY: {
            init_t *init_start = (init_t*)section->start;
            for (size_t i = 0; i < section->size / sizeof(*init_start); i++) {
                init_t init = init_start[i];
                CHECK(0x0 != init);
                init(argc, argv, envv);
            }
            break;
        }
        case INITFINI_FINI_ARRAY: {
            fini_t *fini_start = (fini_t*)section->start;
            // .fini_array finalizers are run backwards
            for (size_t i = section->size / sizeof(*fini_start); i > 0; ) {
                fini_t fini = fini_start[--i];
                CHECK(0x0 != fini);
                fini();
            }
            break;
        }
        default: barf("unknown InitFiniKind");
        }
    }
#endif
    freeInitFiniList(*head);
    *head = NULL;

    freeProgEnvv(envc, envv);
    return true;
}

// Run the constructors/initializers of an ObjectCode.
// Returns 1 on success.
// See Note [Initializers and finalizers (PEi386/ELF)].
bool runInit(struct InitFiniList **head)
{
    sortInitFiniList(head, INCREASING);
    return runInitFini(head);
}

// Run the finalizers of an ObjectCode.
// Returns 1 on success.
// See Note [Initializers and finalizers (PEi386/ELF)].
bool runFini(struct InitFiniList **head)
{
    sortInitFiniList(head, DECREASING);
    return runInitFini(head);
}
