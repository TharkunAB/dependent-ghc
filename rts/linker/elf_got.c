#include "Rts.h"
#include "elf_got.h"
#include "linker/MMap.h"

#include <string.h>

#if defined(OBJFORMAT_ELF)
#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH)
GHC_STATIC_ASSERT(STB_GLOBAL == 1 && STB_WEAK == 2 && STT_SECTION == 3 &&
                  ELF_ST_BIND(0x12) == 1 && ELF_ST_TYPE(0x13) == 3,
                  "Rust ELF symbol tags");
RTS_PRIVATE bool ghc_rust_need_got_slot(uint8_t info);
RTS_PRIVATE size_t ghc_rust_count_got_slots(const Elf_Shdr *sections,
                                             int n_sections,
                                             const uint8_t *image);
RTS_PRIVATE void ghc_rust_assign_got_slots(ElfSymbolTable *tables,
                                            void *got_start);
RTS_PRIVATE bool ghc_rust_fill_got(ElfSymbolTable *tables, ObjectCode *oc,
                                    bool (*resolve)(ObjectCode *, ElfSymbol *));
RTS_PRIVATE int ghc_rust_verify_got(ElfSymbolTable *tables);
RTS_PRIVATE void ghc_rust_free_got(void **start, size_t *size);
GHC_STATIC_ASSERT(SHT_SYMTAB == 2 &&
                  sizeof(Elf_Shdr) == 64 &&
                  offsetof(Elf_Shdr, sh_type) == 4 &&
                  offsetof(Elf_Shdr, sh_offset) == 24 &&
                  offsetof(Elf_Shdr, sh_size) == 32 &&
                  sizeof(Elf_Sym) == 24 &&
                  offsetof(Elf_Sym, st_info) == 4 &&
                  sizeof(ElfSymbol) == 32 &&
                  offsetof(ElfSymbol, got_addr) == 16 &&
                  offsetof(ElfSymbol, elf_sym) == 24 &&
                  sizeof(ElfSymbolTable) == 40 &&
                  offsetof(ElfSymbolTable, symbols) == 8 &&
                  offsetof(ElfSymbolTable, n_symbols) == 16 &&
                  offsetof(ElfSymbolTable, next) == 32,
                  "Rust ELF GOT layout");

bool needGotSlot(Elf_Sym *symbol) {
    return ghc_rust_need_got_slot(symbol->st_info);
}

static bool resolveGotSymbol(ObjectCode *oc, ElfSymbol *symbol) {
    if (STT_NOTYPE == ELF_ST_TYPE(symbol->elf_sym->st_info) ||
        STB_WEAK == ELF_ST_BIND(symbol->elf_sym->st_info)) {
        if (symbol->addr == NULL) {
            symbol->addr = lookupDependentSymbol(symbol->name, oc, NULL);
            if (symbol->addr == NULL) {
                if (strncmp(symbol->name, "_GLOBAL_OFFSET_TABLE_", 21) == 0) {
                    symbol->addr = oc->info->got_start;
                } else {
                    errorBelch("Failed to lookup symbol: %s,"
                               " you might consider using --optimistic-linking\n",
                               symbol->name);
                    if (RtsFlags.MiscFlags.linkerOptimistic) {
                        errorBelch("Failed to lookup symbol: %s,"
                                   " optimistically continuing.\n",
                                   symbol->name);
                        symbol->addr = (void *)0xDEADBEEF;
                    } else {
                        return EXIT_FAILURE;
                    }
                }
            }
        }
    }
    if (symbol->addr == NULL) {
        errorBelch("Something went wrong! Symbol %s has null address.\n",
                   symbol->name);
        return EXIT_FAILURE;
    }
    if (symbol->got_addr == NULL) {
        errorBelch("Not good either!");
        return EXIT_FAILURE;
    }
    return EXIT_SUCCESS;
}
#else
/*
 * Check if we need a global offset table slot for a
 * given symbol
 */
bool
needGotSlot(Elf_Sym * symbol) {
    /* using global here should give an upper bound */
    /* I don't believe we need to relocate STB_LOCAL
     * symbols via the GOT; however I'm unsure about
     * STB_WEAK.
     *
     * Any more restrictive filter here would result
     * in a smaller GOT, which is preferable.
     */
    return ELF_ST_BIND(symbol->st_info) == STB_GLOBAL
        || ELF_ST_BIND(symbol->st_info) == STB_WEAK
        // Section symbols exist primarily for relocation
        // and as such may need a GOT slot.
        || ELF_ST_TYPE(symbol->st_info) == STT_SECTION;

}
#endif

bool
makeGot(ObjectCode * oc) {
    size_t got_slots = 0;

    /* we need to find all symbol tables (elf can have multiple)
     * and need to iterate over all symbols, to check how many
     * got slots we need at most
     */
    ASSERT( oc->info != NULL );
    ASSERT( oc->info->sectionHeader != NULL );
#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH)
    got_slots = ghc_rust_count_got_slots(oc->info->sectionHeader,
                                         oc->n_sections,
                                         (const uint8_t *)oc->info->elfHeader);
#else
    for(int i=0; i < oc->n_sections; i++) {
        if(SHT_SYMTAB == oc->info->sectionHeader[i].sh_type) {
            Elf_Sym *symTab =
                (Elf_Sym*)((uint8_t*)oc->info->elfHeader
                                   + oc->info->sectionHeader[i].sh_offset);
            size_t n_symbols = oc->info->sectionHeader[i].sh_size
                               / sizeof(Elf_Sym);
            for(size_t j=0; j < n_symbols; j++) {
                if(needGotSlot(&symTab[j])) {
                    got_slots += 1;
                }
            }
        }
    }
#endif
    if(got_slots > 0) {
        oc->info->got_size = got_slots * sizeof(void *);
        void * mem = mmapAnonForLinker(oc->info->got_size);
        if (mem == NULL) {
            errorBelch("MAP_FAILED. errno=%d", errno);
            return EXIT_FAILURE;
        }

        oc->info->got_start = (void*)mem;
        /* update got_addr */
#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH)
        ghc_rust_assign_got_slots(oc->info->symbolTables,
                                  oc->info->got_start);
#else
        size_t slot = 0;
        for(ElfSymbolTable *symTab = oc->info->symbolTables;
            symTab != NULL; symTab = symTab->next) {

            for(size_t i=0; i < symTab->n_symbols; i++)
                if(needGotSlot(symTab->symbols[i].elf_sym))
                    symTab->symbols[i].got_addr
                            = (uint8_t *)oc->info->got_start
                              + (slot++ * sizeof(void*));
        }
#endif
    }
    return EXIT_SUCCESS;
}

bool
fillGot(ObjectCode * oc) {
    /* fill the GOT table */
#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH)
    if (ghc_rust_fill_got(oc->info->symbolTables, oc, resolveGotSymbol)) {
        return EXIT_FAILURE;
    }
#else
    for(ElfSymbolTable *symTab = oc->info->symbolTables;
        symTab != NULL; symTab = symTab->next) {

        for(size_t i=0; i < symTab->n_symbols; i++) {
            ElfSymbol * symbol = &symTab->symbols[i];

            if(needGotSlot(symbol->elf_sym)) {

                /* no type are undefined symbols */
                // Note STT_SECTION symbols should have their address
                // set prior to the fillGot call in ocResolve_ELF.
                if(   STT_NOTYPE == ELF_ST_TYPE(symbol->elf_sym->st_info)
                   || STB_WEAK   == ELF_ST_BIND(symbol->elf_sym->st_info)) {
                    if(0x0 == symbol->addr) {
                        symbol->addr = lookupDependentSymbol(symbol->name, oc, NULL);
                        if(0x0 == symbol->addr) {
                            if(0 == strncmp(symbol->name,"_GLOBAL_OFFSET_TABLE_",21)) {
                                symbol->addr = oc->info->got_start;
                            } else {
                                errorBelch("Failed to lookup symbol: %s,"
                                           " you might consider using --optimistic-linking\n",
                                           symbol->name);

                                // if --optimistic-linking is passed into the
                                // RTS we allow the linker to optimistically
                                // continue
                                if (RtsFlags.MiscFlags.linkerOptimistic) {
                                    errorBelch("Failed to lookup symbol: %s,"
                                               " optimistically continuing.\n",
                                               symbol->name);
                                    symbol->addr = (void*) 0xDEADBEEF;
                                } else {
                                    return EXIT_FAILURE;
                                }

                            }
                        }
                    } else {
                        // we already have the address.
                    }
                } /* else it was defined somewhere in the same object, and
                  * we should have the address already.
                  */

                if(0x0 == symbol->addr) {
                    errorBelch(
                        "Something went wrong! Symbol %s has null address.\n",
                            symbol->name);
                    return EXIT_FAILURE;
                }

                if(0x0 == symbol->got_addr) {
                    errorBelch("Not good either!");
                    return EXIT_FAILURE;
                }

                *(void**)symbol->got_addr = symbol->addr;
            }
        }
    }
#endif

    // We are done initializing the GOT; freeze it.
    if(mprotect(oc->info->got_start, oc->info->got_size, PROT_READ) != 0) {
        sysErrorBelch("unable to protect memory");
    }
    return EXIT_SUCCESS;
}

bool
verifyGot(ObjectCode * oc) {
#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH)
    int failure = ghc_rust_verify_got(oc->info->symbolTables);
    CHECK(failure != 1);
    CHECK(failure != 2);
#else
    for(ElfSymbolTable *symTab = oc->info->symbolTables;
        symTab != NULL; symTab = symTab->next) {
        for(size_t i=0; i < symTab->n_symbols; i++) {
            ElfSymbol * symbol = &symTab->symbols[i];
            if(symbol->got_addr) {
                CHECK((void*)(*(void**)symbol->got_addr)
                      == (void*)symbol->addr);
            }
            CHECK(0 == ((uintptr_t)symbol->addr & 0xffff000000000000));
        }
    }
#endif
    return EXIT_SUCCESS;
}

void
freeGot(ObjectCode * oc) {
//    munmapForLinker(oc->info->got_start, oc->info->got_size, "freeGot);
#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH)
    ghc_rust_free_got(&oc->info->got_start, &oc->info->got_size);
#else
    oc->info->got_start = 0x0;
    oc->info->got_size = 0;
#endif
}
#endif
