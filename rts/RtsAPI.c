/* ----------------------------------------------------------------------------
 *
 * (c) The GHC Team, 1998-2001
 *
 * API for invoking Haskell functions via the RTS
 *
 * --------------------------------------------------------------------------*/

#include "rts/PosixSource.h"
#include "Rts.h"
#include "RtsAPI.h"
#include "RtsFlags.h"
#include "HsFFI.h"

#include "RtsUtils.h"
#include "Prelude.h"
#include "Schedule.h"
#include "Capability.h"
#include "StableName.h"
#include "StablePtr.h"
#include "Threads.h"
#include "Weak.h"
#include "sm/NonMoving.h"

#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH)
#define GHC_RUST_RTS_API_GETTERS 1
#define GHC_RUST_RTS_API_NATIVE 1
#if !defined(PROFILING)
#define GHC_RUST_RTS_API_CONSTRUCTORS 1
GHC_STATIC_ASSERT(sizeof(StgHeader) == sizeof(void *) &&
                  offsetof(StgHeader, info) == 0 &&
                  offsetof(StgClosure, payload) == sizeof(void *) &&
                  offsetof(StgThunk, payload) == 2 * sizeof(void *) &&
                  sizeofW(StgHeader) + 1 == 2 &&
                  sizeofW(StgThunk) + 2 == 4,
                  "Rust RTS constructor layout");
RTS_PRIVATE HaskellObj ghc_rust_rts_make_boxed(Capability *cap,
                                                const StgInfoTable *info,
                                                const void *value,
                                                size_t value_size,
                                                StgClosure *cached);
RTS_PRIVATE HaskellObj ghc_rust_rts_make_application(Capability *cap,
                                                      HaskellObj function,
                                                      HaskellObj argument,
                                                      const StgInfoTable *info);
#endif
RTS_PRIVATE HaskellObj ghc_rust_rts_make_string(Capability *cap, char *text,
                                                HaskellObj unpack);
GHC_STATIC_ASSERT(sizeof(HsFunPtr) == sizeof(void *), "HsFunPtr size");
GHC_STATIC_ASSERT(sizeof(StgWord) == sizeof(uint64_t), "RTS payload word size");
GHC_STATIC_ASSERT(sizeof(SchedulerStatus) == sizeof(int) &&
                  NoStatus == 0 && Success == 1 && Killed == 2 &&
                  Interrupted == 3 && HeapExhausted == 4,
                  "Rust scheduler status values");
RTS_PRIVATE void ghc_rust_rts_write_u8(void *payload, uint8_t value);
RTS_PRIVATE void ghc_rust_rts_write_u16(void *payload, uint16_t value);
RTS_PRIVATE void ghc_rust_rts_write_u32(void *payload, uint32_t value);
RTS_PRIVATE void ghc_rust_rts_write_u64(void *payload, uint64_t value);
RTS_PRIVATE void ghc_rust_rts_write_float(void *payload, HsFloat value);
RTS_PRIVATE void ghc_rust_rts_write_double(void *payload, HsDouble value);
RTS_PRIVATE void ghc_rust_rts_write_pointer(void *payload, void *value);
RTS_PRIVATE void ghc_rust_rts_write_application(void *payload, HaskellObj f, HaskellObj arg);
RTS_PRIVATE HaskellObj ghc_rust_rts_mk_bool(HsBool value, HaskellObj false_closure,
                                           HaskellObj true_closure);
RTS_PRIVATE void ghc_rust_rts_done(void);
RTS_PRIVATE HsChar ghc_rust_rts_get_char(const void *payload);
RTS_PRIVATE HsInt ghc_rust_rts_get_int(const void *payload);
RTS_PRIVATE HsInt8 ghc_rust_rts_get_int8(const void *payload);
RTS_PRIVATE HsInt16 ghc_rust_rts_get_int16(const void *payload);
RTS_PRIVATE HsInt32 ghc_rust_rts_get_int32(const void *payload);
RTS_PRIVATE HsInt64 ghc_rust_rts_get_int64(const void *payload);
RTS_PRIVATE HsWord ghc_rust_rts_get_word(const void *payload);
RTS_PRIVATE HsWord8 ghc_rust_rts_get_word8(const void *payload);
RTS_PRIVATE HsWord16 ghc_rust_rts_get_word16(const void *payload);
RTS_PRIVATE HsWord32 ghc_rust_rts_get_word32(const void *payload);
RTS_PRIVATE HsWord64 ghc_rust_rts_get_word64(const void *payload);
RTS_PRIVATE HsFloat ghc_rust_rts_get_float(const void *payload);
RTS_PRIVATE HsDouble ghc_rust_rts_get_double(const void *payload);
RTS_PRIVATE void *ghc_rust_rts_get_pointer(const void *payload);
RTS_PRIVATE HsBool ghc_rust_rts_get_bool(StgWord tag, StgWord constructor_tag);
RTS_PRIVATE void ghc_rust_rts_eval_gen(Capability **cap, HaskellObj p,
                                       HaskellObj *ret, W_ stack_size);
RTS_PRIVATE void ghc_rust_rts_eval_strict_io(Capability **cap, HaskellObj p,
                                             HaskellObj *ret, W_ stack_size);
RTS_PRIVATE void ghc_rust_rts_eval_lazy_io(Capability **cap, HaskellObj p,
                                           HaskellObj *ret, W_ stack_size);
RTS_PRIVATE void ghc_rust_rts_eval_incall(Capability **cap, HaskellObj p,
                                          HaskellObj *ret, W_ stack_size,
                                          bool lock_thread, size_t flags_offset,
                                          StgWord32 locked_flag);
RTS_PRIVATE void ghc_rust_rts_eval_stable_io(Capability **cap, HaskellObj p,
                                             HaskellObj *ret, W_ stack_size,
                                             HaskellObj run_main,
                                             size_t flags_offset,
                                             StgWord32 flags);
RTS_PRIVATE void ghc_rust_rts_list_threads(StgTSO *head, StgTSO *end,
                                           size_t link_offset,
                                           ListThreadsCb cb, void *user);
RTS_PRIVATE uint32_t ghc_rust_rts_choose_putmvar_capability(int requested,
                                                              int preferred,
                                                              uint32_t enabled);
RTS_PRIVATE void ghc_rust_rts_try_putmvar(Task *task, Capability *cap,
                                           HsStablePtr mvar,
                                           StgClosure *value,
                                           StgStablePtr value_ptr,
                                           spEntry **stable_table,
                                           Task **running_task,
                                           Capability **task_cap,
                                           PutMVar **queue,
                                           bool threaded,
                                           void (*acquire)(Capability *),
                                           void (*release)(Capability *),
                                           void (*release_cap)(Capability *));
RTS_PRIVATE Capability *ghc_rust_rts_lock(Task *task, bool running_finalizers,
                                           bool already_paused);
RTS_PRIVATE void ghc_rust_rts_unlock(Capability *cap,
                                      void (*acquire)(Capability *),
                                      void (*release_cap)(Capability *, bool),
                                      void (*release)(Capability *));
RTS_PRIVATE Capability *ghc_rust_rts_pause_token_capability(PauseToken *token);
RTS_PRIVATE PauseToken *ghc_rust_rts_pause(Task *task, Task **pausing_task,
                                           Capability **task_cap_slot,
                                           bool owns_cap, bool in_haskell,
                                           void (*stop_all)(Capability **, Task *));
RTS_PRIVATE void ghc_rust_rts_resume(Task *task, Task **pausing_task,
                                      PauseToken *token, uint32_t n_caps,
                                      void (*release_all)(uint32_t,
                                                          Capability *, Task *));
RTS_PRIVATE bool ghc_rust_rts_is_paused(Task **pausing_task);
RTS_PRIVATE void ghc_rust_rts_list_misc_roots(ListRootsCb cb, void *user);
RTS_PRIVATE void ghc_rust_rts_push_gen(StgPtr *sp, StgClosure *closure,
                                       const StgInfoTable *enter);
RTS_PRIVATE void ghc_rust_rts_push_io(StgPtr *sp, StgClosure *closure,
                                      const StgInfoTable *ap_v,
                                      const StgInfoTable *enter);
RTS_PRIVATE void ghc_rust_rts_push_strict_io(StgPtr *sp, StgClosure *closure,
                                             const StgInfoTable *force_io,
                                             const StgInfoTable *ap_v,
                                             const StgInfoTable *enter);
RTS_PRIVATE SchedulerStatus ghc_rust_rts_get_sched_status(
    const SchedulerStatus *status);
RTS_PRIVATE void ghc_rust_rts_check_sched_status(
    const char *site, Capability *cap, const SchedulerStatus *status,
    bool threaded);
#endif

/* ----------------------------------------------------------------------------
   Building Haskell objects from C datatypes.
   ------------------------------------------------------------------------- */
HaskellObj
rts_mkChar (Capability *cap, HsChar c)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  StgWord value = (StgWord)(StgChar)c;
  StgClosure *cached = c <= MAX_CHARLIKE ? (StgClosure *)CHARLIKE_CLOSURE(c) : NULL;
  return ghc_rust_rts_make_boxed(cap, Czh_con_info, &value, sizeof(value), cached);
#else
  StgClosure *p;
  // See Note [Precomputed static closures]
  if (c <= MAX_CHARLIKE) {
    p = (StgClosure *)CHARLIKE_CLOSURE(c);
  } else {
    p = (StgClosure *)allocate(cap, CONSTR_sizeW(0,1));
    SET_HDR(p, Czh_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_write_u64(p->payload, (StgWord)(StgChar)c);
#else
    p->payload[0] = (StgClosure *)(StgWord)(StgChar)c;
#endif
  }
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkInt (Capability *cap, HsInt i)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  StgInt value = i;
  StgClosure *cached = i >= MIN_INTLIKE && i <= MAX_INTLIKE ? (StgClosure *)INTLIKE_CLOSURE(i) : NULL;
  return ghc_rust_rts_make_boxed(cap, Izh_con_info, &value, sizeof(value), cached);
#else
  StgClosure *p;
  // See Note [Precomputed static closures]
  if (i >= MIN_INTLIKE && i <= MAX_INTLIKE) {
    p = (StgClosure *)INTLIKE_CLOSURE(i);
  } else {
    p = (StgClosure *)allocate(cap,CONSTR_sizeW(0,1));
    SET_HDR(p, Izh_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_write_u64(p->payload, (StgWord)i);
#else
    *(StgInt *)p->payload = i;
#endif
  }
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkInt8 (Capability *cap, HsInt8 i)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, I8zh_con_info, &i, sizeof(i), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,CONSTR_sizeW(0,1));
  SET_HDR(p, I8zh_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_u8(p->payload, (StgWord8)i);
#else
  *(StgInt8 *)p->payload = i;
#endif
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkInt16 (Capability *cap, HsInt16 i)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, I16zh_con_info, &i, sizeof(i), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,CONSTR_sizeW(0,1));
  SET_HDR(p, I16zh_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_u16(p->payload, (StgWord16)i);
#else
  *(StgInt16 *)p->payload = i;
#endif
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkInt32 (Capability *cap, HsInt32 i)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, I32zh_con_info, &i, sizeof(i), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,CONSTR_sizeW(0,1));
  SET_HDR(p, I32zh_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_u32(p->payload, (StgWord32)i);
#else
  *(StgInt32 *)p->payload = i;
#endif
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkInt64 (Capability *cap, HsInt64 i)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, I64zh_con_info, &i, sizeof(i), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,CONSTR_sizeW(0,sizeofW(StgInt64)));
  SET_HDR(p, I64zh_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_u64(p->payload, (StgWord64)i);
#else
  ASSIGN_Int64((P_)&(p->payload[0]), i);
#endif
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkWord (Capability *cap, HsWord i)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, Wzh_con_info, &i, sizeof(i), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,CONSTR_sizeW(0,1));
  SET_HDR(p, Wzh_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_u64(p->payload, i);
#else
  *(StgWord *)p->payload = i;
#endif
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkWord8 (Capability *cap, HsWord8 w)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, W8zh_con_info, &w, sizeof(w), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,CONSTR_sizeW(0,1));
  SET_HDR(p, W8zh_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_u8(p->payload, w);
#else
  *(StgWord8 *)p->payload = w;
#endif
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkWord16 (Capability *cap, HsWord16 w)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, W16zh_con_info, &w, sizeof(w), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,CONSTR_sizeW(0,1));
  SET_HDR(p, W16zh_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_u16(p->payload, w);
#else
  *(StgWord16 *)p->payload = w;
#endif
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkWord32 (Capability *cap, HsWord32 w)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, W32zh_con_info, &w, sizeof(w), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,CONSTR_sizeW(0,1));
  SET_HDR(p, W32zh_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_u32(p->payload, w);
#else
  *(StgWord32 *)p->payload = w;
#endif
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkWord64 (Capability *cap, HsWord64 w)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, W64zh_con_info, &w, sizeof(w), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,CONSTR_sizeW(0,sizeofW(StgWord64)));
  SET_HDR(p, W64zh_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_u64(p->payload, w);
#else
  ASSIGN_Word64((P_)&(p->payload[0]), w);
#endif
  return TAG_CLOSURE(1, p);
#endif
}


HaskellObj
rts_mkFloat (Capability *cap, HsFloat f)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, Fzh_con_info, &f, sizeof(f), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,CONSTR_sizeW(0,1));
  SET_HDR(p, Fzh_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_float(p->payload, f);
#else
  ASSIGN_FLT((P_)p->payload, (StgFloat)f);
#endif
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkDouble (Capability *cap, HsDouble d)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, Dzh_con_info, &d, sizeof(d), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,CONSTR_sizeW(0,sizeofW(StgDouble)));
  SET_HDR(p, Dzh_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_double(p->payload, d);
#else
  ASSIGN_DBL((P_)p->payload, (StgDouble)d);
#endif
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkStablePtr (Capability *cap, HsStablePtr s)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, StablePtr_con_info, &s, sizeof(s), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,sizeofW(StgHeader)+1);
  SET_HDR(p, StablePtr_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_pointer(p->payload, s);
#else
  p->payload[0] = (StgClosure *)s;
#endif
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkPtr (Capability *cap, HsPtr a)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, Ptr_con_info, &a, sizeof(a), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,sizeofW(StgHeader)+1);
  SET_HDR(p, Ptr_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_pointer(p->payload, a);
#else
  p->payload[0] = (StgClosure *)a;
#endif
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkFunPtr (Capability *cap, HsFunPtr a)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
  return ghc_rust_rts_make_boxed(cap, FunPtr_con_info, &a, sizeof(a), NULL);
#else
  StgClosure *p = (StgClosure *)allocate(cap,sizeofW(StgHeader)+1);
  SET_HDR(p, FunPtr_con_info, CCS_SYSTEM);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_write_pointer(p->payload, (void *)a);
#else
  p->payload[0] = (StgClosure *)a;
#endif
  return TAG_CLOSURE(1, p);
#endif
}

HaskellObj
rts_mkBool (Capability *cap STG_UNUSED, HsBool b)
{
#if defined(GHC_RUST_RTS_API_NATIVE)
  return ghc_rust_rts_mk_bool(b, (StgClosure *)False_closure,
                            (StgClosure *)True_closure);
#else
  if (b) {
    return TAG_CLOSURE(2, (StgClosure *)True_closure);
  } else {
    return TAG_CLOSURE(1, (StgClosure *)False_closure);
  }
#endif
}

HaskellObj
rts_mkString (Capability *cap, char *s)
{
#if defined(GHC_RUST_RTS_API_NATIVE)
  return ghc_rust_rts_make_string(cap, s, (StgClosure *)unpackCString_closure);
#else
  return rts_apply(cap, (StgClosure *)unpackCString_closure, rts_mkPtr(cap,s));
#endif
}

HaskellObj
rts_apply (Capability *cap, HaskellObj f, HaskellObj arg)
{
#if defined(GHC_RUST_RTS_API_CONSTRUCTORS)
    return ghc_rust_rts_make_application(cap, f, arg, (StgInfoTable *)&stg_ap_2_upd_info);
#else
    StgThunk *ap;

    ap = (StgThunk *)allocate(cap,sizeofW(StgThunk) + 2);
    // Here we don't want to use CCS_SYSTEM, because it's a hidden cost centre,
    // and evaluating Haskell code under a hidden cost centre leads to
    // confusing profiling output. (#7753)
    SET_HDR(ap, (StgInfoTable *)&stg_ap_2_upd_info, CCS_MAIN);
#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_write_application(ap->payload, f, arg);
#else
    ap->payload[0] = f;
    ap->payload[1] = arg;
#endif
    return (StgClosure *)ap;
#endif
}

/* ----------------------------------------------------------------------------
   Deconstructing Haskell objects

   We would like to assert that we have the right kind of object in
   each case, but this is problematic because in GHCi the info table
   for the D# constructor (say) might be dynamically loaded.  Hence we
   omit these assertions for now.
   ------------------------------------------------------------------------- */

HsChar
rts_getChar (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == Czh_con_info ||
    //        p->header.info == Czh_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_char(UNTAG_CLOSURE(p)->payload);
#else
    return (StgChar)(StgWord)(UNTAG_CLOSURE(p)->payload[0]);
#endif
}

HsInt
rts_getInt (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == Izh_con_info ||
    //        p->header.info == Izh_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_int(UNTAG_CLOSURE(p)->payload);
#else
    return *(HsInt *)(UNTAG_CLOSURE(p)->payload);
#endif
}

HsInt8
rts_getInt8 (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == I8zh_con_info ||
    //        p->header.info == I8zh_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_int8(UNTAG_CLOSURE(p)->payload);
#else
    return *(HsInt8 *)(UNTAG_CLOSURE(p)->payload);
#endif
}

HsInt16
rts_getInt16 (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == I16zh_con_info ||
    //        p->header.info == I16zh_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_int16(UNTAG_CLOSURE(p)->payload);
#else
    return *(HsInt16 *)(UNTAG_CLOSURE(p)->payload);
#endif
}

HsInt32
rts_getInt32 (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == I32zh_con_info ||
    //        p->header.info == I32zh_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_int32(UNTAG_CLOSURE(p)->payload);
#else
    return *(HsInt32 *)(UNTAG_CLOSURE(p)->payload);
#endif
}

HsInt64
rts_getInt64 (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == I64zh_con_info ||
    //        p->header.info == I64zh_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_int64(UNTAG_CLOSURE(p)->payload);
#else
    return PK_Int64((P_)&(UNTAG_CLOSURE(p)->payload[0]));
#endif
}

HsWord
rts_getWord (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == Wzh_con_info ||
    //        p->header.info == Wzh_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_word(UNTAG_CLOSURE(p)->payload);
#else
    return *(HsWord *)(UNTAG_CLOSURE(p)->payload);
#endif
}

HsWord8
rts_getWord8 (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == W8zh_con_info ||
    //        p->header.info == W8zh_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_word8(UNTAG_CLOSURE(p)->payload);
#else
    return *(HsWord8 *)(UNTAG_CLOSURE(p)->payload);
#endif
}

HsWord16
rts_getWord16 (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == W16zh_con_info ||
    //        p->header.info == W16zh_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_word16(UNTAG_CLOSURE(p)->payload);
#else
    return *(HsWord16 *)(UNTAG_CLOSURE(p)->payload);
#endif
}

HsWord32
rts_getWord32 (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == W32zh_con_info ||
    //        p->header.info == W32zh_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_word32(UNTAG_CLOSURE(p)->payload);
#else
    return *(HsWord32 *)(UNTAG_CLOSURE(p)->payload);
#endif
}

HsWord64
rts_getWord64 (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == W64zh_con_info ||
    //        p->header.info == W64zh_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_word64(UNTAG_CLOSURE(p)->payload);
#else
    return PK_Word64((P_)&(UNTAG_CLOSURE(p)->payload[0]));
#endif
}

HsFloat
rts_getFloat (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == Fzh_con_info ||
    //        p->header.info == Fzh_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_float(UNTAG_CLOSURE(p)->payload);
#else
    return (float)(PK_FLT((P_)UNTAG_CLOSURE(p)->payload));
#endif
}

HsDouble
rts_getDouble (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == Dzh_con_info ||
    //        p->header.info == Dzh_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_double(UNTAG_CLOSURE(p)->payload);
#else
    return (double)(PK_DBL((P_)UNTAG_CLOSURE(p)->payload));
#endif
}

HsStablePtr
rts_getStablePtr (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == StablePtr_con_info ||
    //        p->header.info == StablePtr_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_pointer(UNTAG_CLOSURE(p)->payload);
#else
    return (StgStablePtr)(UNTAG_CLOSURE(p)->payload[0]);
#endif
}

HsPtr
rts_getPtr (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == Ptr_con_info ||
    //        p->header.info == Ptr_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_pointer(UNTAG_CLOSURE(p)->payload);
#else
    return (Capability *)(UNTAG_CLOSURE(p)->payload[0]);
#endif
}

HsFunPtr
rts_getFunPtr (HaskellObj p)
{
    // See comment above:
    // ASSERT(p->header.info == FunPtr_con_info ||
    //        p->header.info == FunPtr_static_info);
#if defined(GHC_RUST_RTS_API_GETTERS)
    return ghc_rust_rts_get_pointer(UNTAG_CLOSURE(p)->payload);
#else
    return (void *)(UNTAG_CLOSURE(p)->payload[0]);
#endif
}

HsBool
rts_getBool (HaskellObj p)
{
    const StgWord tag = GET_CLOSURE_TAG(p);
#if defined(GHC_RUST_RTS_API_GETTERS)
    if (tag > 0) {
        return ghc_rust_rts_get_bool(tag, 0);
    }
    const StgInfoTable *info = get_itbl((const StgClosure *)UNTAG_CONST_CLOSURE(p));
    return ghc_rust_rts_get_bool(0, info->srt);
#else
    if (tag > 0) {
        return tag - 1;
    }

    const StgInfoTable *info;

    info = get_itbl((const StgClosure *)UNTAG_CONST_CLOSURE(p));
    if (info->srt == 0) { // srt is the constructor tag
        return 0;
    } else {
        return 1;
    }
#endif
}

/* -----------------------------------------------------------------------------
   Creating threads
   -------------------------------------------------------------------------- */

#if !defined(GHC_RUST_RTS_API_NATIVE)
INLINE_HEADER void pushClosure   (StgTSO *tso, StgWord c) {
  tso->stackobj->sp--;
  tso->stackobj->sp[0] = (W_) c;
}
#endif

StgTSO *
createGenThread (Capability *cap, W_ stack_size,  StgClosure *closure)
{
  StgTSO *t;
  t = createThread (cap, stack_size);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_push_gen(&t->stackobj->sp, closure, &stg_enter_info);
#else
  pushClosure(t, (W_)closure);
  pushClosure(t, (W_)&stg_enter_info);
#endif
  return t;
}

StgTSO *
createIOThread (Capability *cap, W_ stack_size,  StgClosure *closure)
{
  StgTSO *t;
  t = createThread (cap, stack_size);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_push_io(&t->stackobj->sp, closure, &stg_ap_v_info,
                        &stg_enter_info);
#else
  pushClosure(t, (W_)&stg_ap_v_info);
  pushClosure(t, (W_)closure);
  pushClosure(t, (W_)&stg_enter_info);
#endif
  return t;
}

/*
 * Same as above, but also evaluate the result of the IO action
 * to whnf while we're at it.
 */

StgTSO *
createStrictIOThread(Capability *cap, W_ stack_size,  StgClosure *closure)
{
  StgTSO *t;
  t = createThread(cap, stack_size);
#if defined(GHC_RUST_RTS_API_NATIVE)
  ghc_rust_rts_push_strict_io(&t->stackobj->sp, closure, &stg_forceIO_info,
                               &stg_ap_v_info, &stg_enter_info);
#else
  pushClosure(t, (W_)&stg_forceIO_info);
  pushClosure(t, (W_)&stg_ap_v_info);
  pushClosure(t, (W_)closure);
  pushClosure(t, (W_)&stg_enter_info);
#endif
  return t;
}

/* ----------------------------------------------------------------------------
   Evaluating Haskell expressions

   The running task (capability->running_task) must be bounded i.e. you must
   call newBoundTask() before calling these functions. Note that rts_lock() and
   rts_pause() both call newBoundTask().
   ------------------------------------------------------------------------- */

void rts_eval (/* inout */ Capability **cap,
               /* in    */ HaskellObj p,
               /* out */   HaskellObj *ret)
{
#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_eval_gen(cap, p, ret, RtsFlags.GcFlags.initialStkSize);
#else
    StgTSO *tso;

    tso = createGenThread(*cap, RtsFlags.GcFlags.initialStkSize, p);
    scheduleWaitThread(tso,ret,cap);
#endif
}

void rts_eval_ (/* inout */ Capability **cap,
                /* in    */ HaskellObj p,
                /* in    */ unsigned int stack_size,
                /* out   */ HaskellObj *ret)
{
#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_eval_gen(cap, p, ret, stack_size);
#else
    StgTSO *tso;

    tso = createGenThread(*cap, stack_size, p);
    scheduleWaitThread(tso,ret,cap);
#endif
}

/*
 * rts_evalIO() evaluates a value of the form (IO a), forcing the action's
 * result to WHNF before returning.
 */
void rts_evalIO (/* inout */ Capability **cap,
                 /* in    */ HaskellObj p,
                 /* out */   HaskellObj *ret)
{
#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_eval_strict_io(cap, p, ret, RtsFlags.GcFlags.initialStkSize);
#else
    StgTSO* tso;

    tso = createStrictIOThread(*cap, RtsFlags.GcFlags.initialStkSize, p);
    scheduleWaitThread(tso,ret,cap);
#endif
}

/*
 * rts_inCall() is similar to rts_evalIO, but expects to be called as an incall,
 * and is not expected to be called by user code directly.
 */
void rts_inCall (/* inout */ Capability **cap,
                 /* in    */ HaskellObj p,
                 /* out */   HaskellObj *ret)
{
#if defined(GHC_RUST_RTS_API_NATIVE)
    bool lock_thread = (*cap)->running_task->preferred_capability != -1;
    if (lock_thread) {
        ASSERT((*cap)->no == ((*cap)->running_task->preferred_capability % enabled_capabilities));
    }
    ghc_rust_rts_eval_incall(cap, p, ret, RtsFlags.GcFlags.initialStkSize,
                             lock_thread, offsetof(StgTSO, flags), TSO_LOCKED);
#else
    StgTSO* tso;

    tso = createStrictIOThread(*cap, RtsFlags.GcFlags.initialStkSize, p);
    if ((*cap)->running_task->preferred_capability != -1) {
        // enabled_capabilities should not change between here and waitCapability()
        ASSERT((*cap)->no == ((*cap)->running_task->preferred_capability % enabled_capabilities));
        // we requested explicit affinity; don't move this thread from now on.
        tso->flags |= TSO_LOCKED;
    }
    scheduleWaitThread(tso,ret,cap);
#endif
}

/*
 * rts_evalStableIOMain() is suitable for calling main Haskell thread
 * stored in (StablePtr (IO a)) it calls rts_evalStableIO but wraps
 * function in GHC.TopHandler.runMainIO that installs top_handlers.
 * See #12903.
 */
void rts_evalStableIOMain(/* inout */ Capability **cap,
                          /* in    */ HsStablePtr s,
                          /* out   */ HsStablePtr *ret)
{
    StgClosure *p, *r;
    SchedulerStatus stat;

    p = (StgClosure *)deRefStablePtr(s);
#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_eval_stable_io(cap, p, &r, RtsFlags.GcFlags.initialStkSize,
                                runMainIO_closure, offsetof(StgTSO, flags),
                                TSO_BLOCKEX | TSO_INTERRUPTIBLE);
#else
    StgTSO* tso;
    StgClosure *w;
    w = rts_apply(*cap, runMainIO_closure, p);
    tso = createStrictIOThread(*cap, RtsFlags.GcFlags.initialStkSize, w);
    // async exceptions are always blocked by default in the created
    // thread.  See #1048.
    tso->flags |= TSO_BLOCKEX | TSO_INTERRUPTIBLE;
    scheduleWaitThread(tso,&r,cap);
#endif
    stat = rts_getSchedStatus(*cap);

    if (stat == Success && ret != NULL) {
        ASSERT(r != NULL);
        *ret = getStablePtr((StgPtr)r);
    }
}

/*
 * rts_evalStableIO() is suitable for calling from Haskell.  It
 * evaluates a value of the form (StablePtr (IO a)), forcing the
 * action's result to WHNF before returning.  The result is returned
 * in a StablePtr.
 */
void rts_evalStableIO (/* inout */ Capability **cap,
                       /* in    */ HsStablePtr s,
                       /* out */   HsStablePtr *ret)
{
    StgClosure *p, *r;
    SchedulerStatus stat;

    p = (StgClosure *)deRefStablePtr(s);
#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_eval_stable_io(cap, p, &r, RtsFlags.GcFlags.initialStkSize,
                                NULL, offsetof(StgTSO, flags),
                                TSO_BLOCKEX | TSO_INTERRUPTIBLE);
#else
    StgTSO* tso;
    tso = createStrictIOThread(*cap, RtsFlags.GcFlags.initialStkSize, p);
    // async exceptions are always blocked by default in the created
    // thread.  See #1048.
    tso->flags |= TSO_BLOCKEX | TSO_INTERRUPTIBLE;
    scheduleWaitThread(tso,&r,cap);
#endif
    stat = rts_getSchedStatus(*cap);

    if (stat == Success && ret != NULL) {
        ASSERT(r != NULL);
        *ret = getStablePtr((StgPtr)r);
    }
}

/*
 * Like rts_evalIO(), but doesn't force the action's result.
 */
void rts_evalLazyIO (/* inout */ Capability **cap,
                     /* in    */ HaskellObj p,
                     /* out */   HaskellObj *ret)
{
#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_eval_lazy_io(cap, p, ret, RtsFlags.GcFlags.initialStkSize);
#else
    StgTSO *tso;

    tso = createIOThread(*cap, RtsFlags.GcFlags.initialStkSize, p);
    scheduleWaitThread(tso,ret,cap);
#endif
}

void rts_evalLazyIO_ (/* inout */ Capability **cap,
                      /* in    */ HaskellObj p,
                      /* in    */ unsigned int stack_size,
                      /* out   */ HaskellObj *ret)
{
#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_eval_lazy_io(cap, p, ret, stack_size);
#else
    StgTSO *tso;

    tso = createIOThread(*cap, stack_size, p);
    scheduleWaitThread(tso,ret,cap);
#endif
}

/* Convenience function for decoding the returned status. */

GHC_STATIC_ASSERT(SchedulerStatus_End == 5, "Add new SchedulerStatus switch case below");

void
rts_checkSchedStatus (char* site, Capability *cap)
{
#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_check_sched_status(site, cap,
                                     &cap->running_task->incall->rstat,
#if defined(THREADED_RTS)
                                     true);
#else
                                     false);
#endif
#else
    SchedulerStatus rc = cap->running_task->incall->rstat;
    switch (rc) {
    case NoStatus:
        errorBelch("%s: no status, not ok", site);
        stg_exit(EXIT_FAILURE);
    case Success:
        return;
    case Killed:
        errorBelch("%s: uncaught exception", site);
        stg_exit(EXIT_FAILURE);
    case Interrupted:
        errorBelch("%s: interrupted", site);
#if defined(THREADED_RTS)
        // The RTS is shutting down, and the process will probably
        // soon exit.  We don't want to preempt the shutdown
        // by exiting the whole process here, so we just terminate the
        // current thread.  Don't forget to release the cap first though.
        rts_unlock(cap);
        shutdownThread();
#else
        stg_exit(EXIT_FAILURE);
#endif
    case HeapExhausted:
        errorBelch("%s: out of memory", site);
        stg_exit(EXIT_FAILURE);
    default:
        errorBelch("%s: SchedulerStatus code (%d) unknown", site, rc);
        stg_exit(EXIT_FAILURE);
    }
#endif
}

SchedulerStatus
rts_getSchedStatus (Capability *cap)
{
#if defined(GHC_RUST_RTS_API_NATIVE)
    return ghc_rust_rts_get_sched_status(&cap->running_task->incall->rstat);
#else
    return cap->running_task->incall->rstat;
#endif
}

#if defined(THREADED_RTS)
// The task that paused the RTS. The rts_pausing_task variable is owned by the
// task that owns all capabilities (there is at most one such task).
//
// It's possible to remove this and instead define the pausing task as whichever
// task owns all capabilities, but using `rts_pausing_task` leads to marginally
// cleaner code/API and better error messages.
RTS_PUBLIC Task * rts_pausing_task = NULL;
#if defined(GHC_RUST_RTS_API_NATIVE)
#define RTS_PAUSING_TASK_READ() RELAXED_LOAD(&rts_pausing_task)
#else
#define RTS_PAUSING_TASK_READ() rts_pausing_task
#endif
#endif

Capability *
rts_lock (void)
{
    Capability *cap;
    Task *task;

    // Bound the current task. This is necessary to support rts_eval* functions.
    task = newBoundTask();

#if defined(GHC_RUST_RTS_API_NATIVE)
    bool already_paused = false;
#if defined(THREADED_RTS)
    already_paused = RTS_PAUSING_TASK_READ() == task;
#endif
    cap = ghc_rust_rts_lock(task, task->running_finalizers, already_paused);
#else

    if (task->running_finalizers) {
        errorBelch("error: a C finalizer called back into Haskell.\n"
                   "   This was previously allowed, but is disallowed in GHC 6.10.2 and later.\n"
                   "   To create finalizers that may call back into Haskell, use\n"
                   "   Foreign.Concurrent.newForeignPtr instead of Foreign.newForeignPtr.");
        stg_exit(EXIT_FAILURE);
    }

#if defined(THREADED_RTS)
    if (rts_pausing_task == task) {
        errorBelch("error: rts_lock: The RTS is already paused by this thread.\n"
                   "   There is no need to call rts_lock if you have already called rts_pause.");
        stg_exit(EXIT_FAILURE);
    }
#endif

    cap = NULL;
    waitForCapability(&cap, task);
#endif

    if (task->incall->prev_stack == NULL) {
      // This is a new outermost call from C into Haskell land.
      // Until the corresponding call to rts_unlock, this task
      // is doing work on behalf of the RTS.
      traceTaskCreate(task, cap);
    }

    return (Capability *)cap;
}

// Exiting the RTS: we hold a Capability that is not necessarily the
// same one that was originally returned by rts_lock(), because
// rts_evalIO() etc. may return a new one.  Now that we have
// investigated the return value, we can release the Capability,
// and free the Task (in that order).

#if defined(GHC_RUST_RTS_API_NATIVE)
static void acquireRtsUnlockLock(Capability *cap)
{
    ACQUIRE_LOCK(&cap->lock);
}

static void releaseRtsUnlockLock(Capability *cap)
{
    RELEASE_LOCK(&cap->lock);
}
#endif

void
rts_unlock (Capability *cap)
{
    Task *task;

    task = cap->running_task;
    ASSERT_FULL_CAPABILITY_INVARIANTS(cap,task);

    // Now release the Capability. With the capability released, GC
    // may happen. NB. does not try to put the current Task on the
    // worker queue.
    // NB. keep cap->lock held while we call exitMyTask(). This
    // is necessary during shutdown, where we want the invariant that
    // after shutdownCapability(), all the Tasks associated with the
    // Capability have completed their shutdown too. Otherwise we
    // could have exitMyTask()/workerTaskStop() running at some
    // random point in the future, which causes problems for
    // freeTaskManager().
#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_unlock(cap, acquireRtsUnlockLock, releaseCapability_,
                        releaseRtsUnlockLock);
#else
    ACQUIRE_LOCK(&cap->lock);
    releaseCapability_(cap,false);

    // Finally, we can release the Task to the free list.
    exitMyTask();
    RELEASE_LOCK(&cap->lock);
#endif

    if (task->incall == NULL) {
      // This is the end of an outermost call from C into Haskell land.
      // From here on, the task goes back to C land and we should not count
      // it as doing work on behalf of the RTS.
      traceTaskDelete(task);
    }
}

struct PauseToken_ {
    Capability *capability;
};

#if defined(GHC_RUST_RTS_API_NATIVE)
GHC_STATIC_ASSERT(sizeof(PauseToken) == sizeof(void *), "Rust pause token size");
#endif

Capability *pauseTokenCapability(PauseToken *pauseToken) {
#if defined(GHC_RUST_RTS_API_NATIVE)
    return ghc_rust_rts_pause_token_capability(pauseToken);
#else
    return pauseToken->capability;
#endif
}

#if defined(THREADED_RTS)

// See Note [Locking and Pausing the RTS]
PauseToken *rts_pause (void)
{

    // Wait for any nonmoving collection to finish before pausing the RTS.
    // The nonmoving collector needs to synchronise with the mutator,
    // so pausing the mutator while a collection is ongoing might lead to deadlock or
    // capabilities being prematurely re-awoken.
    if (RtsFlags.GcFlags.useNonmoving) {
        nonmovingBlockConcurrentMark(true);
    }


    // It is an error if this thread already paused the RTS. If another
    // thread has paused the RTS, then rts_pause will block until rts_resume is
    // called (and compete with other threads calling rts_pause). The blocking
    // behavior is implied by the use of `stopAllCapabilities`.
    Task * task = getMyTask();
#if defined(GHC_RUST_RTS_API_NATIVE)
    bool owns_cap = task->cap && RELAXED_LOAD(&task->cap->running_task) == task;
    return ghc_rust_rts_pause(task, &rts_pausing_task, &task->cap,
                              owns_cap, owns_cap && task->cap->in_haskell,
                              stopAllCapabilities);
#else
    if (rts_pausing_task == task)
    {
        // This task already passed the RTS.
        errorBelch("error: rts_pause: This thread has already paused the RTS.");
        stg_exit(EXIT_FAILURE);
    }

    // The current task must not own a capability. This is true for non-worker
    // threads e.g. when making a safe FFI call. We allow pausing when
    // `task->cap->running_task != task` because the capability can be taken by
    // other capabilities. Doing this check is justified because rts_pause is a
    // user facing function and we want good error reporting. We also don't
    // expect rts_pause to be performance critical.
    //
    // N.B. we use a relaxed load since there is no easy way to synchronize
    // here and this check is ultimately just a convenience for the user..
    if (task->cap && RELAXED_LOAD(&task->cap->running_task) == task)
    {
        // This task owns a capability (and it can't be taken by other capabilities).
        errorBelch(task->cap->in_haskell
            ? ("error: rts_pause: attempting to pause via an unsafe FFI call.\n"
               "   Perhaps a 'foreign import unsafe' should be 'safe'?")
            : ("error: rts_pause: attempting to pause from a Task that owns a capability.\n"
               "   Have you already acquired a capability e.g. with rts_lock?"));
        stg_exit(EXIT_FAILURE);
    }

    // Bound the current task. This is necessary to support rts_eval* functions.
    task = newBoundTask();
    stopAllCapabilities(NULL, task);

    // Now we own all capabilities so we own rts_pausing_task and may set it.
    rts_pausing_task = task;

    PauseToken *token = stgMallocBytes(sizeof(PauseToken), "rts_pause");
    token->capability = task->cap;
    return token;
#endif
}

static void assert_isPausedOnMyTask(const char *functionName);

// See Note [Locking and Pausing the RTS]. The pauseToken argument is here just
// for symmetry with rts_pause and to match the pattern of rts_lock/rts_unlock.
void rts_resume (PauseToken *pauseToken)
{
    assert_isPausedOnMyTask("rts_resume");
    Task * task = getMyTask();

#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_resume(task, &rts_pausing_task, pauseToken,
                        getNumCapabilities(), releaseAllCapabilities);
#else
    // Now we own all capabilities so we own rts_pausing_task and may write to
    // it.
    rts_pausing_task = NULL;

    // releaseAllCapabilities will not block because the current task owns all
    // capabilities.
    releaseAllCapabilities(getNumCapabilities(), NULL, task);
    exitMyTask();
    stgFree(pauseToken);
#endif

    if (RtsFlags.GcFlags.useNonmoving) {
        nonmovingUnblockConcurrentMark();
    }
}

// See RtsAPI.h
bool rts_isPaused(void)
{
#if defined(GHC_RUST_RTS_API_NATIVE)
    return ghc_rust_rts_is_paused(&rts_pausing_task);
#else
    return rts_pausing_task != NULL;
#endif
}

// Check that the rts_pause was called on this thread/task and this thread owns
// all capabilities. If not, outputs an error and exits with EXIT_FAILURE.
static void assert_isPausedOnMyTask(const char *functionName)
{
    Task * task = getMyTask();
    if (RTS_PAUSING_TASK_READ() == NULL)
    {
        errorBelch (
            "error: %s: the rts is not paused. Did you forget to call rts_pause?",
            functionName);
        stg_exit(EXIT_FAILURE);
    }

    if (task != RTS_PAUSING_TASK_READ())
    {
        // We don't have ownership of rts_pausing_task, so it may have changed
        // just after the above read. Still, we are guaranteed that
        // rts_pausing_task won't be set to the current task (because the
        // current task is here now!), so the error messages are still correct.
        errorBelch (
            "error: %s: called from a different OS thread than rts_pause.",
            functionName);

        stg_exit(EXIT_FAILURE);
    }

    // Check that we own all capabilities.
    for (unsigned int i = 0; i < getNumCapabilities(); i++)
    {
        Capability *cap = getCapability(i);
        if (cap->running_task != task)
        {
            errorBelch (
                "error: %s: the pausing thread does not own all capabilities.\n"
                "   Have you manually released a capability after calling rts_pause?",
                functionName);
            stg_exit(EXIT_FAILURE);
        }
    }
}

// See RtsAPI.h
void rts_listThreads(ListThreadsCb cb, void *user)
{
    assert_isPausedOnMyTask("rts_listThreads");

    // The rts is paused and can only be resumed by the current thread. Hence it
    // is safe to read global thread data.

    for (uint32_t g=0; g < RtsFlags.GcFlags.generations; g++) {
        StgTSO *tso = generations[g].threads;
#if defined(GHC_RUST_RTS_API_NATIVE)
        ghc_rust_rts_list_threads(tso, END_TSO_QUEUE,
                                  offsetof(StgTSO, global_link), cb, user);
#else
        while (tso != END_TSO_QUEUE) {
            cb(user, tso);
            tso = tso->global_link;
        }
#endif
    }
}

#if !defined(GHC_RUST_RTS_API_NATIVE)
struct list_roots_ctx {
    ListRootsCb cb;
    void *user;
};

// This is an evac_fn.
static void list_roots_helper(void *user, StgClosure **p) {
    struct list_roots_ctx *ctx = (struct list_roots_ctx *) user;
    ctx->cb(ctx->user, *p);
}
#endif

// See RtsAPI.h
void rts_listMiscRoots (ListRootsCb cb, void *user)
{
    assert_isPausedOnMyTask("rts_listMiscRoots");

#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_list_misc_roots(cb, user);
#else
    struct list_roots_ctx ctx;
    ctx.cb = cb;
    ctx.user = user;

    threadStableNameTable(&list_roots_helper, (void *)&ctx);
    threadStablePtrTable(&list_roots_helper, (void *)&ctx);
#endif
}

#else
PauseToken STG_NORETURN
*rts_pause (void)
{
    errorBelch("Warning: Pausing the RTS is only possible for "
               "multithreaded RTS.");
    stg_exit(EXIT_FAILURE);
}

void STG_NORETURN
rts_resume (PauseToken *pauseToken STG_UNUSED)
{
    errorBelch("Warning: Resuming the RTS is only possible for "
               "multithreaded RTS.");
    stg_exit(EXIT_FAILURE);
}

bool rts_isPaused(void)
{
    errorBelch("Warning: Pausing/Resuming the RTS is only possible for "
               "multithreaded RTS.");
    return false;
}

// See RtsAPI.h
void rts_listThreads(ListThreadsCb cb STG_UNUSED, void *user STG_UNUSED)
{
    errorBelch("Warning: rts_listThreads is only possible for multithreaded RTS.");
}

// See RtsAPI.h
void rts_listMiscRoots (ListRootsCb cb STG_UNUSED, void *user STG_UNUSED)
{
    errorBelch("Warning: rts_listMiscRoots is only possible for multithreaded RTS.");
}
#endif

void rts_done (void)
{
#if defined(GHC_RUST_RTS_API_NATIVE)
    ghc_rust_rts_done();
#else
    freeMyTask();
#endif
}

/* -----------------------------------------------------------------------------
   tryPutMVar from outside Haskell

   The C call

      hs_try_putmvar(cap, mvar)

   is equivalent to the Haskell call

      tryPutMVar mvar ()

   but it is

     * non-blocking: takes a bounded, short, amount of time
     * asynchronous: the actual putMVar may be performed after the
       call returns.  That's why hs_try_putmvar() doesn't return a
       result to say whether the put succeeded.

   NOTE: this call transfers ownership of the StablePtr to the RTS, which will
   free it after the tryPutMVar has taken place.  The reason is that otherwise,
   it would be very difficult for the caller to arrange to free the StablePtr
   in all circumstances.

   There's also hs_try_putmvar_with_value(cap, mvar, value) which
   allows putting a custom value other than () in the MVar, typically
   a closure created by one of rts_mk*() functions.

   For more details, see the section "Waking up Haskell threads from C" in the
   User's Guide.
   -------------------------------------------------------------------------- */

#if defined(GHC_RUST_RTS_API_NATIVE)
GHC_STATIC_ASSERT(sizeof(spEntry) == sizeof(void *) &&
                  offsetof(spEntry, addr) == 0,
                  "Rust stable pointer entry layout");
GHC_STATIC_ASSERT(sizeof(PutMVar) == 3 * sizeof(void *) &&
                  offsetof(PutMVar, mvar) == 0 &&
                  offsetof(PutMVar, value) == sizeof(void *) &&
                  offsetof(PutMVar, link) == 2 * sizeof(void *),
                  "Rust putMVar queue entry layout");

static void acquireTryPutMVarLock(Capability *cap)
{
#if defined(THREADED_RTS)
    ACQUIRE_LOCK(&cap->lock);
#else
    (void)cap;
#endif
}

static void releaseTryPutMVarLock(Capability *cap)
{
#if defined(THREADED_RTS)
    RELEASE_LOCK(&cap->lock);
#else
    (void)cap;
#endif
}

static void releaseTryPutMVarCapability(Capability *cap)
{
#if defined(THREADED_RTS)
    releaseCapability(cap);
#else
    (void)cap;
#endif
}
#endif

void hs_try_putmvar (/* in */ int capability,
                     /* in */ HsStablePtr mvar)
{
    hs_try_putmvar_with_value(capability, mvar, TAG_CLOSURE(1, Unit_closure));
}

void hs_try_putmvar_with_value (/* in */ int capability,
                                /* in */ HsStablePtr mvar,
                                /* in */ StgClosure *value)
{
#if defined(GHC_RUST_RTS_API_NATIVE)
    Task *task = getMyTask();
    StgStablePtr value_ptr = NULL;
#if defined(THREADED_RTS)
    // Keep the value live if the request waits in the capability queue.
    value_ptr = getStablePtr((StgPtr)value);
#endif
    uint32_t cap_no = ghc_rust_rts_choose_putmvar_capability(
        capability, task->preferred_capability, enabled_capabilities);
    Capability *cap = getCapability(cap_no);
    PutMVar **queue = NULL;
    bool threaded = false;
#if defined(THREADED_RTS)
    queue = &cap->putMVars;
    threaded = true;
#endif
    ghc_rust_rts_try_putmvar(task, cap, mvar, value, value_ptr,
                             &stable_ptr_table, &cap->running_task,
                             &task->cap, queue, threaded,
                             acquireTryPutMVarLock, releaseTryPutMVarLock,
                             releaseTryPutMVarCapability);
#else
    Task *task = getMyTask();
    Capability *cap;
    Capability *task_old_cap USED_IF_THREADS;
#if defined(THREADED_RTS)
    // Keep the value live if the request waits in the capability queue.
    StgStablePtr value_ptr = getStablePtr((StgPtr)value);
#endif

    if (capability < 0) {
        capability = task->preferred_capability;
        if (capability < 0) {
            capability = 0;
        }
    }
    cap = getCapability(capability % enabled_capabilities);

#if !defined(THREADED_RTS)

    performTryPutMVar(cap, (StgMVar*)deRefStablePtr(mvar), value);
    freeStablePtr(mvar);

#else

    ACQUIRE_LOCK(&cap->lock);
    // If the capability is free, we can perform the tryPutMVar immediately
    if (cap->running_task == NULL) {
        cap->running_task = task;
        task_old_cap = task->cap;
        task->cap = cap;
        RELEASE_LOCK(&cap->lock);

        performTryPutMVar(cap, (StgMVar*)deRefStablePtr(mvar), value);

        freeStablePtr(mvar);
        freeStablePtr(value_ptr);

        // Wake up the capability, which will start running the thread that we
        // just awoke (if there was one).
        releaseCapability(cap);
        task->cap = task_old_cap;
    } else {
        PutMVar *p = stgMallocBytes(sizeof(PutMVar),"hs_try_putmvar");
        // We cannot deref the StablePtr if we don't have a capability,
        // so we have to store it and deref it later.
        p->value = value_ptr;
        p->mvar = mvar;
        p->link = cap->putMVars;
        cap->putMVars = p;
        RELEASE_LOCK(&cap->lock);
    }

#endif
#endif
}
