module Rules.Rts (rtsRules, rtsRustObjects) where

import Hadrian.Oracles.ArgsHash (trackArgsHash)
import Hadrian.Target (target)
import Hadrian.Utilities
import Settings.Builders.Common

vanillaNativeCrates :: [(String, String)]
vanillaNativeCrates =
    [ ("vanilla-capability-native", "vanilla_capability_native")
    , ("vanilla-foreign-call-native", "vanilla_foreign_call_native")
    , ("vanilla-schedule-api-native", "vanilla_schedule_api_native")
    , ("vanilla-schedule-loop-native", "vanilla_schedule_loop_native")
    , ("vanilla-schedule-helpers-native", "vanilla_schedule_helpers_native")
    , ("vanilla-schedule-gc-native", "vanilla_schedule_gc_native")
    , ("vanilla-shutdown-native", "vanilla_shutdown_native")
    , ("vanilla-gc-roots-native", "vanilla_gc_roots_native")
    , ("vanilla-fork-process-native", "vanilla_fork_process_native")
    ]

vanillaAdditionalStems :: [String]
vanillaAdditionalStems =
    [ "poll-vanilla-native", "idle-gc-vanilla-native"
    , "gc-collector-native", "gc-prepare-native", "gc-evac-native"
    , "gc-todo-native", "gc-scavenge-native", "gc-evac-special-native"
    , "gc-evac-marked-native", "gc-evac-compact-native", "gc-evac-complex-native"
    , "gc-scavenge-block-native", "gc-scavenge-complex-native"
    , "gc-scavenge-srt-native", "gc-scavenge-stack-native"
    , "gc-evac-blackhole-native", "gc-scavenge-fun-args-native"
    , "gc-scavenge-tso-native", "gc-scavenge-static-native"
    , "gc-scavenge-one-native", "gc-scavenge-large-native"
    , "gc-scavenge-weak-compact-native", "gc-mut-list-native"
    , "gc-prepare-generations-native", "gc-finish-generations-native"
    , "gc-resize-generations-native", "gc-resize-nursery-native"
    , "gc-finish-stats-native", "gc-return-memory-native"
    , "gc-sweep-native", "gc-compact-or-sweep-native"
    , "gc-weak-native", "gc-resurrect-native"
    , "nonmoving-remset-native", "nonmoving-thunk-native"
    , "nonmoving-tso-stack-native", "nonmoving-mark-state-native"
    , "nonmoving-liveness-native", "nonmoving-sweep-bridge-native"
    , "weak-finalizer-native", "thread-pause-stack-native", "interpreter-native"
    ]

-- Note [Rust RTS objects by way]
-- ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
-- RTS layouts and entry behavior can differ by way. Build the main Rust object
-- once for each way. Give it the same way units as the library that links it.

-- | This rule has priority 3 to override the general rule for generating shared
-- library files (see Rules.Library.libraryRules).
rtsRules :: Rules ()
rtsRules = priority 3 $ do
    root <- buildRootRules
    -- Solve the recursive dependency between the rts and ghc-internal
    -- on Windows by creating an import lib for the ghc-internal dll,
    -- to be linked into the rts dll.
    forM_ [Stage1, Stage2, Stage3 ] $ \ stage -> do
        let buildPath = root -/- buildDir (rtsContext stage)
        -- allWays omits these two combined RTS ways.
        -- See Note [Closure size build constants] in rts/rust/ClosureSizeConstants.c.
        forM_ (map wayFromUnits (subsequences [minBound .. maxBound])) $ \rtsWay -> do
            forM_ [ ("closure-size", "closure_size", "ClosureSizeConstants", "CLOSURE_SIZE_LAYOUT_RS")
                  , ("mark-slop-native", "mark_slop_native", "MarkSlopNativeConstants", "MARK_SLOP_LAYOUT_RS")
                  , ("heap-pointers", "heap_pointers", "HeapPointerConstants", "HEAP_POINTER_LAYOUT_RS")
                  , ("startup", "stg_startup", "StartupConstants", "STARTUP_LAYOUT_RS")
                  , ("flags-native", "rts_flags_native", "FlagsConstants", "RTS_FLAGS_LAYOUT_RS")
                  , ("storage-barriers-native", "storage_barriers_native", "StorageBarrierConstants", "STORAGE_BARRIERS_LAYOUT_RS")
                  , ("thread-api-native", "thread_api_native", "ThreadApiConstants", "THREAD_API_LAYOUT_RS")
                  , ("primops-array-native", "primops_array_native", "ArrayPrimopsConstants", "ARRAY_PRIMOPS_LAYOUT_RS")
                  , ("alloc-array-native", "alloc_array_native", "AllocArrayNativeConstants", "ALLOC_ARRAY_LAYOUT_RS")
                  , ("task-native", "task_native", "TaskNativeConstants", "TASK_NATIVE_LAYOUT_RS")
                  , ("top-handler-native", "top_handler_native", "TopHandlerConstants", "TOP_HANDLER_LAYOUT_RS")
                  , ("update-frames-native", "stg_update_frames_native", "UpdateFrameConstants", "UPDATE_FRAME_LAYOUT_RS")
                  , ("io-manager-select-native", "io_manager_select_native", "IOManagerSelectConstants", "IO_MANAGER_SELECT_LAYOUT_RS")
                  , ("schedule-queue-native", "schedule_queue_native", "ScheduleQueueConstants", "SCHEDULE_QUEUE_LAYOUT_RS")
                  , ("mblock-native", "mblock_native", "MBlockNativeConstants", "MBLOCK_NATIVE_LAYOUT_RS")
                  , ("block-alloc-native", "block_alloc_native", "BlockAllocNativeConstants", "BLOCK_ALLOC_LAYOUT_RS")
                  , ("primops-mutable-native", "primops_mutable_native", "MutablePrimopsConstants", "MUTABLE_PRIMOPS_LAYOUT_RS")
                  , ("blackhole-queues-native", "blackhole_queues_native", "BlackholeQueueConstants", "BLACKHOLE_QUEUE_LAYOUT_RS")
                  , ("blackhole-entry-native", "blackhole_entry_native", "BlackholeEntryConstants", "BLACKHOLE_ENTRY_LAYOUT_RS")
                  , ("closure-table-native", "closure_table_native", "ClosureTableNativeConstants", "CLOSURE_TABLE_NATIVE_LAYOUT_RS")
                  , ("clone-array-native", "primops_clone_array_native", "CloneArrayConstants", "CLONE_ARRAY_LAYOUT_RS")
                  , ("storage-alloc-native", "storage_alloc_native", "StorageNativeConstants", "STORAGE_NATIVE_LAYOUT_RS")
                  , ("blackhole-scheduler-native", "blackhole_scheduler_native", "BlackholeSchedulerConstants", "BLACKHOLE_SCHED_LAYOUT_RS")
                  , ("byte-array-primops-native", "primops_byte_array_native", "ByteArrayPrimopsConstants", "BYTE_ARRAY_PRIMOPS_LAYOUT_RS")
                  , ("io-manager-native", "io_manager_native", "IOManagerNativeConstants", "IO_MANAGER_NATIVE_LAYOUT_RS")
                  , ("exception-entries-native", "exception_entries_native", "ExceptionEntryConstants", "EXCEPTION_ENTRY_LAYOUT_RS")
                  , ("capability-native", "capability_native", "CapabilityNativeConstants", "CAPABILITY_NATIVE_LAYOUT_RS")
                  , ("message-dispatch-native", "message_dispatch_native", "MessageDispatchConstants", "MESSAGE_DISPATCH_LAYOUT_RS")
                  , ("constructor-primops-native", "primops_constructors_native", "ConstructorPrimopsConstants", "CONSTRUCTOR_PRIMOPS_LAYOUT_RS")
                  , ("rts-main-native", "rts_main_native", "RtsMainNativeConstants", "RTS_MAIN_NATIVE_LAYOUT_RS")
                  , ("gc-thread-native", "gc_thread_native", "GCThreadNativeConstants", "GC_THREAD_NATIVE_LAYOUT_RS")
                  , ("capability-handoff-native", "capability_handoff_native", "CapabilityHandoffConstants", "CAPABILITY_HANDOFF_LAYOUT_RS")
                  , ("startup-native", "startup_native", "StartupNativeConstants", "STARTUP_NATIVE_LAYOUT_RS")
                  , ("primops-stm-native", "primops_stm_native", "STMPrimopsConstants", "STM_PRIMOPS_LAYOUT_RS")
                  , ("scheduler-worker-native", "scheduler_worker_native", "SchedulerWorkerConstants", "SCHEDULER_WORKER_LAYOUT_RS")
                  , ("thread-create-native", "thread_create_native", "ThreadCreateConstants", "THREAD_CREATE_LAYOUT_RS")
                  , ("debugger-flags-native", "debugger_flags_native", "DebuggerFlagConstants", "DEBUGGER_FLAG_LAYOUT_RS")
                  , ("timer-native", "timer_native", "TimerNativeConstants", "TIMER_NATIVE_LAYOUT_RS")
                  , ("stm-native", "stm_native", "STMNativeConstants", "STM_NATIVE_LAYOUT_RS")
                  , ("schedule-loop-native", "schedule_loop_native", "ScheduleLoopConstants", "SCHEDULE_LOOP_LAYOUT_RS")
                  , ("stable-name-native", "stable_name_native", "StableNameNativeConstants", "STABLE_NAME_NATIVE_LAYOUT_RS")
                  , ("trace-native", "trace_native", "TraceNativeConstants", "TRACE_NATIVE_LAYOUT_RS")
                  , ("stm-retry-native", "stm_retry_native", "STMRetryConstants", "STM_RETRY_LAYOUT_RS")
                  , ("schedule-helpers-native", "schedule_helpers_native", "ScheduleHelpersConstants", "SCHEDULE_HELPERS_LAYOUT_RS")
                  , ("stm-lifecycle-native", "stm_lifecycle_native", "STMLifecycleConstants", "STM_LIFECYCLE_LAYOUT_RS")
                  , ("gc-aux-native", "gc_aux_native", "GCAuxNativeConstants", "GC_AUX_NATIVE_LAYOUT_RS")
                  , ("hpc-native", "hpc_native", "HpcNativeConstants", "HPC_NATIVE_LAYOUT_RS")
                  , ("mvar-native", "mvar_native", "MVarNativeConstants", "MVAR_NATIVE_LAYOUT_RS")
                  , ("schedule-gc-native", "schedule_gc_native", "ScheduleGcConstants", "SCHEDULE_GC_LAYOUT_RS")
                  , ("spark-native", "spark_native", "SparkNativeConstants", "SPARK_NATIVE_LAYOUT_RS")
                  , ("gc-need-native", "gc_need_native", "GCNeedConstants", "GC_NEED_LAYOUT_RS")
                  , ("linker-dso", "linker_native_dso", "LinkerNativeDsoConstants", "LINKER_NATIVE_DSO_LAYOUT_RS")
                  , ("gc-collector-native", "gc_collector_native", "GCCollectorConstants", "GC_COLLECTOR_LAYOUT_RS")
                  , ("mvar-block-native", "mvar_block_native", "MVarBlockConstants", "MVAR_BLOCK_LAYOUT_RS")
                  , ("thread-control-native", "thread_control_native", "ThreadControlConstants", "THREAD_CONTROL_LAYOUT_RS")
                  , ("gc-prepare-native", "gc_prepare_native", "GCPrepareConstants", "GC_PREPARE_LAYOUT_RS")
                  , ("thread-label-native", "thread_label_native", "ThreadLabelNativeConstants", "THREAD_LABEL_NATIVE_LAYOUT_RS")
                  , ("linker-native-elf", "linker_native_elf", "LinkerNativeElfConstants", "LINKER_NATIVE_ELF_LAYOUT_RS")
                  , ("gc-evac-native", "gc_evac_native", "GCEvacConstants", "GC_EVAC_LAYOUT_RS")
                  , ("gc-todo-native", "gc_todo_native", "GCTodoConstants", "GC_TODO_LAYOUT_RS")
                  , ("gc-scavenge-native", "gc_scavenge_native", "GCScavengeConstants", "GC_SCAVENGE_LAYOUT_RS")
                  , ("mio-native", "mio_native", "MIONativeConstants", "MIO_NATIVE_LAYOUT_RS")
                  , ("poll-vanilla-native", "poll_vanilla_native", "PollVanillaConstants", "POLL_VANILLA_LAYOUT_RS")
                  , ("idle-gc-vanilla-native", "idle_gc_vanilla_native", "IdleGcVanillaConstants", "IDLE_GC_VANILLA_LAYOUT_RS")
                  , ("gc-evac-special-native", "gc_evac_special_native", "GCEvacSpecialConstants", "GC_EVAC_SPECIAL_LAYOUT_RS")
                  , ("gc-evac-marked-native", "gc_evac_marked_native", "GCEvacMarkedConstants", "GC_EVAC_MARKED_LAYOUT_RS")
                  , ("gc-evac-compact-native", "gc_evac_compact_native", "GCCompactNativeConstants", "GC_COMPACT_LAYOUT_RS")
                  , ("gc-evac-complex-native", "gc_evac_complex_native", "GCEvacComplexConstants", "GC_EVAC_COMPLEX_LAYOUT_RS")
                  , ("gc-scavenge-block-native", "gc_scavenge_block_native", "GCScavengeBlockConstants", "GC_SCAVENGE_BLOCK_LAYOUT_RS")
                  , ("thread-metadata-native", "thread_metadata_native", "ThreadMetadataConstants", "THREAD_METADATA_LAYOUT_RS")
                  , ("gc-scavenge-complex-native", "gc_scavenge_complex_native", "GCScavengeComplexConstants", "GC_SCAVENGE_COMPLEX_LAYOUT_RS")
                  , ("gc-scavenge-srt-native", "gc_scavenge_srt_native", "GCScavengeSrtConstants", "GC_SCAVENGE_SRT_LAYOUT_RS")
                  , ("gc-scavenge-stack-native", "gc_scavenge_stack_native", "GCScavengeStackConstants", "GC_SCAVENGE_STACK_LAYOUT_RS")
                  , ("gc-evac-blackhole-native", "gc_evac_blackhole_native", "GCEvacBlackholeConstants", "GC_EVAC_BLACKHOLE_LAYOUT_RS")
                  , ("gc-scavenge-fun-args-native", "gc_scavenge_fun_args_native", "GCScavengeFunArgsConstants", "GC_SCAVENGE_FUN_ARGS_LAYOUT_RS")
                  , ("gc-scavenge-tso-native", "gc_scavenge_tso_native", "GCScavengeTsoConstants", "GC_SCAVENGE_TSO_LAYOUT_RS")
                  , ("gc-scavenge-static-native", "gc_scavenge_static_native", "GCScavengeStaticConstants", "GC_SCAVENGE_STATIC_LAYOUT_RS")
                  , ("gc-scavenge-one-native", "gc_scavenge_one_native", "GCScavengeOneConstants", "GC_SCAVENGE_ONE_LAYOUT_RS")
                  , ("gc-scavenge-large-native", "gc_scavenge_large_native", "GCScavengeLargeConstants", "GC_SCAVENGE_LARGE_LAYOUT_RS")
                  , ("gc-scavenge-weak-compact-native", "gc_scavenge_weak_compact_native", "GCScavengeWeakCompactConstants", "GC_SCAVENGE_WEAK_COMPACT_LAYOUT_RS")
                  , ("gc-mut-list-native", "gc_mut_list_native", "GCMutListConstants", "GC_MUT_LIST_LAYOUT_RS")
                  , ("gc-prepare-generations-native", "gc_prepare_generations_native", "GCPrepareGenerationsConstants", "GC_PREPARE_GENERATIONS_LAYOUT_RS")
                  , ("compact-free-native", "compact_free_native", "CompactFreeNativeConstants", "COMPACT_FREE_LAYOUT_RS")
                  , ("gc-prim-native", "gc_prim_native", "GCPrimNativeConstants", "GC_PRIM_LAYOUT_RS")
                  , ("heap-introspection-primops-native", "heap_introspection_primops_native", "HeapIntrospectionPrimopsConstants", "HEAP_INTROSPECTION_PRIMOPS_LAYOUT_RS")
                  , ("spark-take-native", "spark_take_native", "SparkTakeConstants", "SPARK_TAKE_LAYOUT_RS")
                  , ("weak-primops-native", "weak_primops_native", "WeakPrimopsConstants", "WEAK_PRIMOPS_LAYOUT_RS")
                  , ("exception-followup-native", "exception_followup_native", "ExceptionFollowupConstants", "EXCEPTION_FOLLOWUP_LAYOUT_RS")
                  , ("throw-to-native", "throw_to_native", "ThrowToNativeConstants", "THROW_TO_LAYOUT_RS")
                  , ("caf-native", "caf_native", "CafNativeConstants", "CAF_NATIVE_LAYOUT_RS")
                  , ("gc-finish-generations-native", "gc_finish_generations_native", "GCFinishGenerationsConstants", "GC_FINISH_GENERATIONS_LAYOUT_RS")
                  , ("gc-resize-generations-native", "gc_resize_generations_native", "GCResizeGenerationsConstants", "GC_RESIZE_GENERATIONS_LAYOUT_RS")
                  , ("gc-resize-nursery-native", "gc_resize_nursery_native", "GCResizeNurseryConstants", "GC_RESIZE_NURSERY_LAYOUT_RS")
                  , ("linker-adjustor-native", "linker_adjustor_native", "LinkerAdjustorConstants", "LINKER_ADJUSTOR_LAYOUT_RS")
                  , ("raise-async-native", "raise_async_native", "RaiseAsyncNativeConstants", "RAISE_ASYNC_LAYOUT_RS")
                  , ("gc-finish-stats-native", "gc_finish_stats_native", "GCFinishStatsConstants", "GC_FINISH_STATS_LAYOUT_RS")
                  , ("gc-return-memory-native", "gc_return_memory_native", "GCReturnMemoryConstants", "GC_RETURN_MEMORY_LAYOUT_RS")
                  , ("ap-stack-entry-native", "ap_stack_entry_native", "APStackEntryConstants", "AP_STACK_ENTRY_LAYOUT_RS")
                  , ("gc-sweep-native", "gc_sweep_native", "GCSweepNativeConstants", "GC_SWEEP_LAYOUT_RS")
                  , ("gc-compact-or-sweep-native", "gc_compact_or_sweep_native", "GCCompactOrSweepConstants", "GC_COMPACT_OR_SWEEP_LAYOUT_RS")
                  , ("atomically-thunk-native", "atomically_thunk_native", "AtomicallyThunkConstants", "ATOMICALLY_THUNK_LAYOUT_RS")
                  , ("dummy-ret-native", "dummy_ret_native", "DummyRetConstants", "DUMMY_RET_LAYOUT_RS")
                  , ("stats-native", "stats_native_impl", "StatsNativeConstants", "STATS_NATIVE_LAYOUT_RS")
                  , ("rts-api-native", "rts_api", "RtsApiNativeConstants", "RTS_API_LAYOUT_RS")
                  , ("misc-primops-native", "misc_primops_native", "MiscPrimopsNativeConstants", "MISC_PRIMOPS_LAYOUT_RS")
                  , ("stack-invariants-native", "stack_invariants_native", "StackInvariantsConstants", "STACK_INVARIANTS_LAYOUT_RS")
                  , ("ipe-native", "ipe_native", "IpeNativeConstants", "IPE_NATIVE_LAYOUT_RS")
                  , ("trace-introspection-primops-native", "trace_introspection_primops_native", "TraceIntrospectionPrimopsConstants", "TRACE_INTROSPECTION_PRIMOPS_LAYOUT_RS")
                  , ("gc-weak-native", "gc_weak_native", "GCWeakNativeConstants", "GC_WEAK_LAYOUT_RS")
                  , ("gc-resurrect-native", "gc_resurrect_native", "GCResurrectConstants", "GC_RESURRECT_LAYOUT_RS")
                  , ("weak-finalizer-native", "weak_finalizer_native", "WeakFinalizerNativeConstants", "WEAK_FINALIZER_LAYOUT_RS")
                  , ("exception-core-native", "exception_core_native", "ExceptionCoreConstants", "EXCEPTION_CORE_LAYOUT_RS")
                  , ("raise-exception-scan-native", "raise_exception_scan_native", "RaiseExceptionScanConstants", "RAISE_EXCEPTION_SCAN_LAYOUT_RS")
                  , ("clone-stack-native", "clone_stack_native", "CloneStackNativeConstants", "CLONE_STACK_NATIVE_LAYOUT_RS")
                  , ("ctoi-native", "stg_ctoi_native", "CtoiNativeConstants", "CTOI_NATIVE_LAYOUT_RS")
                  , ("compact-primops-simple-native", "compact_primops_simple_native", "CompactPrimopsSimpleConstants", "COMPACT_PRIMOPS_SIMPLE_LAYOUT_RS")
                  , ("interpreter-native", "interpreter_native", "InterpreterNativeConstants", "INTERPRETER_NATIVE_LAYOUT_RS")
                  , ("nonmoving-remset-native", "nonmoving_remset_native", "NonmovingRemSetConstants", "NONMOVING_REMSET_LAYOUT_RS")
                  , ("nonmoving-startup-native", "nonmoving_startup_native", "NonmovingStartupConstants", "NONMOVING_STARTUP_LAYOUT_RS")
                  , ("nonmoving-thunk-native", "nonmoving_thunk_native", "NonmovingThunkConstants", "NONMOVING_THUNK_LAYOUT_RS")
                  , ("compact-add-native", "compact_add_native", "CompactAddNativeConstants", "COMPACT_ADD_NATIVE_LAYOUT_RS")
                  , ("optional-host-native", "optional_host_native", "OptionalHostConstants", "OPTIONAL_HOST_LAYOUT_RS")
                  , ("compact-contains-native", "compact_contains_native", "CompactContainsNativeConstants", "COMPACT_CONTAINS_NATIVE_LAYOUT_RS")
                  , ("nonmoving-tso-stack-native", "nonmoving_tso_stack_native", "NonmovingTsoStackConstants", "NONMOVING_TSO_STACK_LAYOUT_RS")
                  , ("nonmoving-mark-state-native", "nonmoving_mark_state_native", "NonmovingMarkStateConstants", "NONMOVING_MARK_STATE_LAYOUT_RS")
                  , ("schedule-shutdown-native", "schedule_shutdown_native", "ScheduleShutdownConstants", "SCHEDULE_SHUTDOWN_LAYOUT_RS")
                  , ("nonmoving-liveness-native", "nonmoving_liveness_native", "NonmovingLivenessConstants", "NONMOVING_LIVENESS_LAYOUT_RS")
                  , ("gc-mark-nonmoving-native", "gc_mark_nonmoving_native", "GCMarkNonmovingConstants", "GC_MARK_NONMOVING_LAYOUT_RS")
                  , ("compact-alloc-native", "compact_alloc_native", "CompactAllocNativeConstants", "COMPACT_ALLOC_NATIVE_LAYOUT_RS")
                  , ("nonmoving-sweep-bridge-native", "nonmoving_sweep_bridge_native", "NonmovingSweepBridgeConstants", "NONMOVING_SWEEP_BRIDGE_LAYOUT_RS")
                  , ("list-threads-native", "list_threads_native", "ListThreadsNativeConstants", "LIST_THREADS_NATIVE_LAYOUT_RS")
                  , ("compact-fixup-native", "compact_fixup_native", "CompactFixupNativeConstants", "COMPACT_FIXUP_NATIVE_LAYOUT_RS")
                  , ("nonmoving-scavenge-segment-native", "nonmoving_scavenge_segment_native", "NonmovingScavengeSegmentConstants", "NONMOVING_SCAVENGE_SEGMENT_LAYOUT_RS")
                  , ("nonmoving-scavenge-one-native", "nonmoving_scavenge_one_native", "NonmovingScavengeOneConstants", "NONMOVING_SCAVENGE_ONE_LAYOUT_RS")
                  , ("wait-io-native", "wait_io_native", "WaitIoNativeConstants", "WAIT_IO_NATIVE_LAYOUT_RS")
                  , ("gc-fun-native", "gc_fun_native", "GCFunNativeConstants", "GC_FUN_NATIVE_LAYOUT_RS")
                  , ("thread-pause-stack-native", "thread_pause_stack_native", "ThreadPauseStackConstants", "THREAD_PAUSE_STACK_LAYOUT_RS")
                  , ("gc-nonmoving-copy-native", "gc_nonmoving_copy_native", "GCNonmovingCopyConstants", "GC_NONMOVING_COPY_LAYOUT_RS")
                  , ("atomic-modify-native", "atomic_modify_native", "AtomicModifyNativeConstants", "ATOMIC_MODIFY_NATIVE_LAYOUT_RS")
                  , ("closure-object-primops-native", "closure_object_primops_native", "ClosureObjectPrimopsConstants", "CLOSURE_OBJECT_PRIMOPS_LAYOUT_RS")
                  , ("ap-entry-native", "ap_entry_native", "APEntryNativeConstants", "AP_ENTRY_NATIVE_LAYOUT_RS")
                  , ("foreign-call-native", "foreign_call_native", "ForeignCallNativeConstants", "FOREIGN_CALL_NATIVE_LAYOUT_RS")
                  , ("gc-worker-roots-native", "gc_worker_roots_native", "GCWorkerRootsConstants", "GC_WORKER_ROOTS_LAYOUT_RS")
                  , ("gc-finish-nonmoving-native", "gc_finish_nonmoving_native", "GCFinishNonmovingConstants", "GC_FINISH_NONMOVING_LAYOUT_RS")
                  , ("nonmoving-prepare-segments-native", "nonmoving_prepare_segments_native", "NonmovingPrepareSegmentsConstants", "NONMOVING_PREPARE_SEGMENTS_LAYOUT_RS")
                  , ("nonmoving-sweep-mut-lists-native", "nonmoving_sweep_mut_lists_native", "NonmovingSweepMutListsConstants", "NONMOVING_SWEEP_MUT_LISTS_LAYOUT_RS")
                  , ("nonmoving-mark-drain-native", "nonmoving_mark_drain_native", "NonmovingMarkDrainConstants", "NONMOVING_MARK_DRAIN_LAYOUT_RS")
                  , ("nonmoving-stable-name-sweep-native", "nonmoving_stable_name_sweep_native", "NonmovingStableNameSweepConstants", "NONMOVING_STABLE_NAME_SWEEP_LAYOUT_RS")
                  , ("nonmoving-mark-fixpoint-native", "nonmoving_mark_fixpoint_native", "NonmovingMarkFixpointConstants", "NONMOVING_MARK_FIXPOINT_LAYOUT_RS")
                  , ("nonmoving-trace-one-native", "nonmoving_trace_one_native", "NonmovingTraceOneConstants", "NONMOVING_TRACE_ONE_LAYOUT_RS")
                  , ("continuation-native", "continuation_native", "ContinuationNativeConstants", "CONTINUATION_NATIVE_LAYOUT_RS")
                  , ("caps-resize-native", "caps_resize_native", "CapsResizeNativeConstants", "CAPS_RESIZE_NATIVE_LAYOUT_RS")
                  , ("fork-process-native", "fork_process_native", "ForkProcessNativeConstants", "FORK_PROCESS_NATIVE_LAYOUT_RS")
                  , ("async-exception-primops-native", "async_exception_primops_native", "AsyncExceptionPrimopsConstants", "ASYNC_EXCEPTION_PRIMOPS_LAYOUT_RS")
                  , ("dead-slot-native", "dead_slot_native", "DeadSlotConstants", "DEAD_SLOT_LAYOUT_RS")
                  ] $ \(stem, crate, probeName, layoutEnv) -> do
                let probe  = buildPath -/- ("c/rust/" ++ probeName ++ ".") ++ osuf rtsWay
                    layout = buildPath -/- (stem ++ "-layout-") ++ show rtsWay ++ ".rs"
                    rustObject = buildPath -/- ("rust-rts-" ++ stem ++ "-") ++ show rtsWay ++ ".o"
                layout %> \output -> do
                    need [probe, sourcePath -/- "Rules/Rts.hs"]
                    nmPath <- builderPath (Nm stage)
                    nm <- exeSpawnPath nmPath
                    Stdout symbols <- cmdExe nm ["-P", "-t", "d", "-S", probe]
                    constants <- mapM parseRustLayoutConstant
                        [line | line <- lines symbols, "ghc_rust_" `isPrefixOf` line]
                    when (null constants) $ fail $ "No Rust layout constants in " ++ probe
                    writeFileAtomic output (unlines constants)
                when (stem `notElem` ["primops-mutable-native", "stats-native", "rts-api-native"]) $ rustObject %> \output -> do
                    need [layout]
                    layoutPath <- liftIO $ makeAbsolute layout
                    let modules = case stem of
                            "closure-size" -> ["rts/rust/compact.rs", "rts/rust/nonmoving.rs"]
                            "heap-pointers" -> ["rts/rust/mutable_list.rs"]
                            _ -> []
                        wayCfg = if stem == "mark-slop-native" || stem == "nonmoving-startup-native" || stem `elem` ["ap-entry-native", "foreign-call-native", "gc-worker-roots-native", "gc-finish-nonmoving-native", "nonmoving-prepare-segments-native", "nonmoving-sweep-mut-lists-native", "nonmoving-mark-drain-native", "nonmoving-stable-name-sweep-native", "nonmoving-mark-fixpoint-native", "nonmoving-trace-one-native", "continuation-native", "caps-resize-native", "fork-process-native"] || stem `elem` ["startup", "flags-native", "storage-barriers-native", "primops-array-native", "alloc-array-native", "task-native", "update-frames-native", "io-manager-select-native", "schedule-queue-native", "blackhole-queues-native", "blackhole-entry-native", "closure-table-native", "storage-alloc-native", "blackhole-scheduler-native", "byte-array-primops-native", "io-manager-native", "exception-entries-native", "capability-native", "message-dispatch-native", "constructor-primops-native", "rts-main-native", "gc-thread-native", "capability-handoff-native", "startup-native", "primops-stm-native", "scheduler-worker-native", "thread-create-native", "debugger-flags-native", "timer-native", "stm-native", "schedule-loop-native", "stable-name-native", "trace-native", "stm-retry-native", "schedule-helpers-native", "stm-lifecycle-native", "gc-aux-native", "hpc-native", "mvar-native", "schedule-gc-native", "spark-native", "gc-need-native", "linker-dso", "gc-collector-native", "mvar-block-native", "thread-control-native", "gc-prepare-native", "thread-label-native", "linker-native-elf", "gc-evac-native", "gc-todo-native", "gc-scavenge-native", "mio-native", "gc-evac-special-native", "gc-evac-marked-native", "gc-evac-compact-native", "gc-evac-complex-native", "gc-scavenge-block-native", "thread-metadata-native", "gc-scavenge-complex-native", "gc-scavenge-srt-native", "gc-scavenge-stack-native", "gc-evac-blackhole-native", "gc-scavenge-fun-args-native", "gc-scavenge-tso-native", "gc-scavenge-static-native", "gc-prim-native", "weak-primops-native", "async-exception-primops-native", "dead-slot-native", "gc-scavenge-one-native", "gc-scavenge-large-native", "spark-take-native", "exception-followup-native", "gc-scavenge-weak-compact-native", "gc-mut-list-native", "gc-prepare-generations-native", "compact-free-native", "heap-introspection-primops-native", "throw-to-native", "caf-native", "gc-finish-generations-native", "gc-resize-generations-native", "gc-resize-nursery-native", "linker-adjustor-native", "raise-async-native", "gc-finish-stats-native", "gc-return-memory-native", "ap-stack-entry-native", "gc-sweep-native", "gc-compact-or-sweep-native", "atomically-thunk-native", "dummy-ret-native", "misc-primops-native", "stack-invariants-native", "ipe-native", "trace-introspection-primops-native", "gc-weak-native", "gc-resurrect-native", "weak-finalizer-native", "exception-core-native", "raise-exception-scan-native", "clone-stack-native", "ctoi-native", "compact-primops-simple-native", "interpreter-native", "nonmoving-remset-native", "nonmoving-thunk-native", "compact-add-native", "optional-host-native", "compact-contains-native", "nonmoving-tso-stack-native", "nonmoving-mark-state-native", "schedule-shutdown-native", "nonmoving-liveness-native", "gc-mark-nonmoving-native", "compact-alloc-native", "nonmoving-sweep-bridge-native", "list-threads-native", "compact-fixup-native", "nonmoving-scavenge-segment-native", "nonmoving-scavenge-one-native", "wait-io-native", "gc-fun-native", "thread-pause-stack-native", "gc-nonmoving-copy-native", "atomic-modify-native", "closure-object-primops-native"]
                            then rustRtsWayCfg rtsWay else []
                    buildRustRtsWithEnv [AddEnv layoutEnv layoutPath]
                        stage ("ghc_rts_" ++ crate) ("rts/rust/" ++ crate ++ ".rs") modules
                        (if stem `elem` ["poll-vanilla-native", "idle-gc-vanilla-native"]
                         then rustRtsWayCfg rtsWay else wayCfg) output
            let pauseLayout = buildPath -/- ("caps-resize-native-layout-" ++ show rtsWay ++ ".rs")
                pauseObject = buildPath -/- ("rust-rts-rts-pause-native-" ++ show rtsWay ++ ".o")
            pauseObject %> \output -> do
                need [pauseLayout]
                layoutPath <- liftIO $ makeAbsolute pauseLayout
                buildRustRtsWithEnv [AddEnv "CAPS_RESIZE_NATIVE_LAYOUT_RS" layoutPath]
                    stage "ghc_rts_pause_native" "rts/rust/rts_pause_native.rs" []
                    (rustRtsWayCfg rtsWay) output
            let heapLayout = buildPath -/- ("heapstack-layout-" ++ show rtsWay ++ ".rs")
                heapProbe = buildPath -/- ("c/rust/HeapStackConstants.") ++ osuf rtsWay
                heapObject = buildPath -/- ("rust-rts-heapstack-native-" ++ show rtsWay ++ ".o")
                startupLayout = buildPath -/- ("startup-layout-" ++ show rtsWay ++ ".rs")
            heapLayout %> \output -> do
                need [heapProbe, sourcePath -/- "Rules/Rts.hs"]
                nmPath <- builderPath (Nm stage)
                nm <- exeSpawnPath nmPath
                Stdout symbols <- cmdExe nm ["-P", "-t", "d", "-S", heapProbe]
                constants <- mapM parseRustLayoutConstant
                    [line | line <- lines symbols, "ghc_rust_" `isPrefixOf` line]
                when (null constants) $ fail $ "No Rust layout constants in " ++ heapProbe
                writeFileAtomic output (unlines constants)
            heapObject %> \output -> do
                need [heapLayout, startupLayout]
                heapLayoutPath <- liftIO $ makeAbsolute heapLayout
                startupLayoutPath <- liftIO $ makeAbsolute startupLayout
                buildRustRtsWithEnv
                    [AddEnv "HEAPSTACK_LAYOUT_RS" heapLayoutPath, AddEnv "STARTUP_LAYOUT_RS" startupLayoutPath]
                    stage "ghc_rts_heapstack_native" "rts/rust/stg_heapstack_native.rs" []
                    (rustRtsWayCfg rtsWay) output
            let mutableLayout = buildPath -/- ("primops-mutable-native-layout-" ++ show rtsWay ++ ".rs")
                mutableObject = buildPath -/- ("rust-rts-primops-mutable-native-" ++ show rtsWay ++ ".o")
            mutableObject %> \output -> do
                need [mutableLayout, startupLayout]
                mutableLayoutPath <- liftIO $ makeAbsolute mutableLayout
                startupLayoutPath <- liftIO $ makeAbsolute startupLayout
                buildRustRtsWithEnv
                    [AddEnv "MUTABLE_PRIMOPS_LAYOUT_RS" mutableLayoutPath, AddEnv "STARTUP_LAYOUT_RS" startupLayoutPath]
                    stage "ghc_rts_primops_mutable_native" "rts/rust/primops_mutable_native.rs" []
                    (rustRtsWayCfg rtsWay) output
            let applyLayout = buildPath -/- ("startup-layout-" ++ show rtsWay ++ ".rs")
                applyObject = buildPath -/- ("rust-rts-apply-native-" ++ show rtsWay ++ ".o")
            applyObject %> \output -> do
                need [applyLayout]
                layoutPath <- liftIO $ makeAbsolute applyLayout
                buildRustRtsWithEnv [AddEnv "STARTUP_LAYOUT_RS" layoutPath]
                    stage "ghc_rts_apply_native" "rts/rust/stg_apply_native.rs" []
                    (rustRtsWayCfg rtsWay) output
            let scalarApplyObject = buildPath -/- ("rust-rts-apply-scalar-native-" ++ show rtsWay ++ ".o")
            scalarApplyObject %> \output -> do
                need [applyLayout]
                layoutPath <- liftIO $ makeAbsolute applyLayout
                buildRustRtsWithEnv [AddEnv "STARTUP_LAYOUT_RS" layoutPath]
                    stage "ghc_rts_apply_scalar_native" "rts/rust/stg_apply_scalar_native.rs" []
                    (rustRtsWayCfg rtsWay) output
            let pointerApplyObject = buildPath -/- ("rust-rts-apply-pointers-native-" ++ show rtsWay ++ ".o")
            pointerApplyObject %> \output -> do
                need [applyLayout]
                layoutPath <- liftIO $ makeAbsolute applyLayout
                buildRustRtsWithEnv [AddEnv "STARTUP_LAYOUT_RS" layoutPath]
                    stage "ghc_rts_apply_pointers_native" "rts/rust/stg_apply_pointers_native.rs" []
                    (rustRtsWayCfg rtsWay) output
            let papBcoObject = buildPath -/- ("rust-rts-pap-bco-native-" ++ show rtsWay ++ ".o")
            papBcoObject %> \output ->
                buildRustRts stage "ghc_rts_pap_bco_native"
                    "rts/rust/stg_pap_bco_native.rs" [] (rustRtsWayCfg rtsWay) output
            let stackApplyObject = buildPath -/- ("rust-rts-stack-apply-native-" ++ show rtsWay ++ ".o")
            stackApplyObject %> \output ->
                buildRustRts stage "ghc_rts_stack_apply_native"
                    "rts/rust/stg_stack_apply_native.rs" [] (rustRtsWayCfg rtsWay) output
            let messageInfosObject = buildPath -/- ("rust-rts-message-infos-native-" ++ show rtsWay ++ ".o")
            messageInfosObject %> \output ->
                buildRustRts stage "ghc_rts_message_infos_native"
                    "rts/rust/message_infos_native.rs" [] (rustRtsWayCfg rtsWay) output
            let primopsObject = buildPath -/- ("rust-rts-primops-decode-native-" ++ show rtsWay ++ ".o")
            primopsObject %> \output ->
                buildRustRts stage "ghc_rts_primops_decode_native"
                    "rts/rust/primops_decode_native.rs" [] (rustRtsWayCfg rtsWay) output
            let posixProbe = buildPath -/- ("c/rust/PosixSignalVanillaConstants.") ++ osuf rtsWay
                posixLayout = buildPath -/- ("posix-signal-vanilla-layout-" ++ show rtsWay ++ ".rs")
                posixObject = buildPath -/- ("rust-rts-posix-signals-native-" ++ show rtsWay ++ ".o")
            posixLayout %> \output -> do
                need [posixProbe, sourcePath -/- "Rules/Rts.hs"]
                nmPath <- builderPath (Nm stage)
                nm <- exeSpawnPath nmPath
                Stdout symbols <- cmdExe nm ["-P", "-t", "d", "-S", posixProbe]
                constants <- mapM parseRustLayoutConstant
                    [line | line <- lines symbols, "ghc_rust_" `isPrefixOf` line]
                when (null constants) $ fail $ "No Rust layout constants in " ++ posixProbe
                writeFileAtomic output (unlines constants)
            posixObject %> \output -> do
                need [posixLayout]
                posixLayoutPath <- liftIO $ makeAbsolute posixLayout
                buildRustRtsWithEnv [AddEnv "POSIX_SIGNAL_VANILLA_LAYOUT_RS" posixLayoutPath]
                    stage "ghc_rts_posix_signals_native" "rts/rust/posix_signals_native.rs"
                    [] (rustRtsWayCfg rtsWay) output
            let vanillaProbe = buildPath -/- ("c/rust/VanillaRuntimeConstants.") ++ osuf rtsWay
                vanillaLayout = buildPath -/- ("vanilla-runtime-layout-" ++ show rtsWay ++ ".rs")
            vanillaLayout %> \output -> do
                need [vanillaProbe, sourcePath -/- "Rules/Rts.hs"]
                nmPath <- builderPath (Nm stage)
                nm <- exeSpawnPath nmPath
                Stdout symbols <- cmdExe nm ["-P", "-t", "d", "-S", vanillaProbe]
                constants <- mapM parseRustLayoutConstant
                    [line | line <- lines symbols, "ghc_rust_" `isPrefixOf` line]
                when (null constants) $ fail $ "No Rust layout constants in " ++ vanillaProbe
                writeFileAtomic output (unlines constants)
            forM_ vanillaNativeCrates $ \(stem, crate) -> do
                let vanillaObject = buildPath -/- ("rust-rts-" ++ stem ++ "-" ++ show rtsWay ++ ".o")
                vanillaObject %> \output -> do
                    need [vanillaLayout]
                    vanillaLayoutPath <- liftIO $ makeAbsolute vanillaLayout
                    buildRustRtsWithEnv [AddEnv "VANILLA_RUNTIME_LAYOUT_RS" vanillaLayoutPath]
                        stage ("ghc_rts_" ++ crate) ("rts/rust/" ++ crate ++ ".rs")
                        [] (rustRtsWayCfg rtsWay) output
            let linkerVmObject = buildPath -/- ("rust-rts-linker-posix-vm-native-" ++ show rtsWay ++ ".o")
            linkerVmObject %> \output ->
                buildRustRts stage "ghc_rts_linker_posix_vm_native"
                    "rts/rust/linker_posix_vm_native.rs" [] (rustRtsWayCfg rtsWay) output
            let scheduleGcRequestObject = buildPath -/- ("rust-rts-schedule-gc-request-native-" ++ show rtsWay ++ ".o")
            scheduleGcRequestObject %> \output ->
                buildRustRts stage "ghc_rts_schedule_gc_request_native"
                    "rts/rust/schedule_gc_request_native.rs" [] (rustRtsWayCfg rtsWay) output
            let nonmovingSweepLargeObject = buildPath -/- ("rust-rts-nonmoving-sweep-large-native-" ++ show rtsWay ++ ".o")
            nonmovingSweepLargeObject %> \output ->
                buildRustRts stage "ghc_rts_nonmoving_sweep_large_native"
                    "rts/rust/nonmoving_sweep_large_native.rs" [] (rustRtsWayCfg rtsWay) output
            let affinityObject = buildPath -/- ("rust-rts-osthread-affinity-native-" ++ show rtsWay ++ ".o")
            affinityObject %> \output ->
                buildRustRts stage "ghc_rts_osthread_affinity_native"
                    "rts/rust/osthread_affinity_native.rs" [] (rustRtsWayCfg rtsWay) output
        forM_ (map wayFromUnits (subsequences [minBound .. maxBound])) $ \rtsWay -> do
            let rustMainObject = buildPath -/- ("rust-rts-" ++ show rtsWay ++ ".o")
            rustMainObject %> \output -> do
                largeAddressSpace <- rtsConfigDefines buildPath "USE_LARGE_ADDRESS_SPACE"
                version <- setting ProjectVersion
                let statsLayout = buildPath -/- ("stats-native-layout-" ++ show rtsWay ++ ".rs")
                    apiLayout = buildPath -/- ("rts-api-native-layout-" ++ show rtsWay ++ ".rs")
                need [statsLayout, apiLayout]
                statsLayoutPath <- liftIO $ makeAbsolute statsLayout
                apiLayoutPath <- liftIO $ makeAbsolute apiLayout
                let rustCfg = if largeAddressSpace then ["--cfg", "ghc_use_large_address_space"] else []
                    wayCfg = rustRtsWayCfg rtsWay
                buildRustRtsWithEnv
                    [ AddEnv "GHC_RTS_VERSION" version
                    , AddEnv "GHC_RTS_WAY" ("rts_" ++ show rtsWay)
                    , AddEnv "STATS_NATIVE_LAYOUT_RS" statsLayoutPath
                    , AddEnv "RTS_API_LAYOUT_RS" apiLayoutPath
                    ] stage "ghc_rts" "rts/rust/lib.rs"
                    [ "rts/rust/adjustor.rs"
                    , "rts/rust/adjustor_slots.rs"
                    , "rts/rust/allocator.rs"
                    , "rts/rust/alloc_array.rs"
                    , "rts/rust/atomic_access.rs"
                    , "rts/rust/archive_member.rs"
                    , "rts/rust/block_count.rs"
                    , "rts/rust/occupied_blocks.rs"
                    , "rts/rust/c_finalizers.rs"
                    , "rts/rust/cafs.rs"
                    , "rts/rust/closure_table.rs"
                    , "rts/rust/closure_type_names.rs"
                    , "rts/rust/clone_stack.rs"
                    , "rts/rust/compact_move.rs"
                    , "rts/rust/continuation.rs"
                    , "rts/rust/disassembler.rs"
                    , "rts/rust/dirty_tso_stack.rs"
                    , "rts/rust/closure_flags.rs"
                    , "rts/rust/arena.rs"
                    , "rts/rust/encode.rs"
                    , "rts/rust/elf_got.rs"
                    , "rts/rust/elf_sections.rs"
                    , "rts/rust/elf_section_kind.rs"
                    , "rts/rust/elf_util.rs"
                    , "rts/rust/evac_selector.rs"
                    , "rts/rust/exec_page.rs"
                    , "rts/rust/fd_wakeup.rs"
                    , "rts/rust/eventlog_file_writer.rs"
                    , "rts/rust/eventlog_user_event.rs"
                    , "rts/rust/file_lock.rs"
                    , "rts/rust/finalizer_batch.rs"
                    , "rts/rust/foreign_exports.rs"
                    , "rts/rust/gc_budget.rs"
                    , "rts/rust/gc_todo.rs"
                    , "rts/rust/hash_chain.rs"
                    , "rts/rust/hash_insert.rs"
                    , "rts/rust/hash_walk.rs"
                    , "rts/rust/hash_public.rs"
                    , "rts/rust/hs_iface.rs"
                    , "rts/rust/runtime_options.rs"
                    , "rts/rust/incall.rs"
                    , "rts/rust/interpreter.rs"
                    , "rts/rust/liveness.rs"
                    , "rts/rust/linker_objects.rs"
                    , "rts/rust/mark_count.rs"
                    , "rts/rust/mark_slop.rs"
                    , "rts/rust/mark_weak.rs"
                    , "rts/rust/mmap_prot.rs"
                    , "rts/rust/mut_var_barriers.rs"
                    , "rts/rust/mvar_barriers.rs"
                    , "rts/rust/message_inbox.rs"
                    , "rts/rust/mblock_extents.rs"
                    , "rts/rust/mio.rs"
                    , "rts/rust/prim_float.rs"
                    , "rts/rust/proddable.rs"
                    , "rts/rust/report_memory_map.rs"
                    , "rts/rust/rts_api.rs"
                    , "rts/rust/rts_startup.rs"
                    , "rts/rust/rts_messages.rs"
                    , "rts/rust/rts_config.rs"
                    , "rts/rust/rts_symbols.rs"
                    , "rts/rust/run_queue.rs"
                    , "rts/rust/pool.rs"
                    , "rts/rust/posix_time.rs"
                    , "rts/rust/posix_signals.rs"
                    , "rts/rust/posix_memory.rs"
                    , "rts/rust/posix_resources.rs"
                    , "rts/rust/process_args.rs"
                    , "rts/rust/posix_signal_delivery.rs"
                    , "rts/rust/physical_memory.rs"
                    , "rts/rust/spin_lock.rs"
                    , "rts/rust/stg_run.rs"
                    , "rts/rust/stg_apply_zero.rs"
                    , "rts/rust/stg_misc_closures.rs"
                    , "rts/rust/stg_std_thunks_native.rs"
                    , "rts/rust/stats.rs"
                    , "rts/rust/stats_native_impl.rs"
                    , "rts/rust/stm_lookup.rs"
                    , "rts/rust/stable_name.rs"
                    , "rts/rust/stable_ptr.rs"
                    , "rts/rust/storage_need.rs"
                    , "rts/rust/static_ptr_table.rs"
                    , "rts/rust/spt_native.rs"
                    , "rts/rust/simd_minmax.rs"
                    , "rts/rust/symbol_info.rs"
                    , "rts/rust/suspended_calls.rs"
                    , "rts/rust/sweep.rs"
                    , "rts/rust/thread_label.rs"
                    , "rts/rust/thread_id.rs"
                    , "rts/rust/timer.rs"
                    , "rts/rust/trace_flags.rs"
                    , "rts/rust/traverse_heap.rs"
                    , "rts/rust/tty.rs"
                    , "rts/rust/unique_globals.rs"
                    , "rts/rust/timeout_queue.rs"
                    , "rts/rust/top_handler.rs"
                    , "rts/rust/tso_links.rs"
                    , "rts/rust/vector_quot_rem.rs"
                    , "rts/rust/builtin_closures.rs"
                    , "rts/rust/check_unload.rs"
                    , "rts/rust/hpc_word.rs"
                    , "rts/rust/hs_ffi.rs"
                    , "rts/rust/idle_gc.rs"
                    , "rts/rust/init_fini.rs"
                    , "rts/rust/m32_size.rs"
                    , "rts/rust/m32_page_pool.rs"
                    , "rts/rust/native_adjustor.rs"
                    , "rts/rust/native_code_ranges.rs"
                    , "rts/rust/nonmoving_allocate.rs"
                    , "rts/rust/nonmoving_shortcut.rs"
                    , "rts/rust/nonmoving_scav.rs"
                    , "rts/rust/nonmoving_prune_groups.rs"
                    , "rts/rust/osthreads.rs"
                    , "rts/rust/posix_ticker.rs"
                    , "rts/rust/posix_timeout.rs"
                    , "rts/rust/rts_main.rs"
                    , "rts/rust/rts_utils.rs"
                    , "rts/rust/sanity.rs"
                    , "rts/rust/scav_bitmap.rs"
                    , "rts/rust/sparks.rs"
                    , "rts/rust/select_delay.rs"
                    , "rts/rust/symbol_extras.rs"
                    ] (rustCfg ++ wayCfg) output
        buildPath -/- "rust-rts-prim-bits.o" %>
            buildRustRts stage "ghc_rts_prim_bits" "rts/rust/prim_bits.rs" [] []
        buildPath -/- "rust-rts-default-hooks.o" %>
            buildRustRts stage "ghc_rts_default_hooks" "rts/rust/default_hooks.rs" [] []
        buildPath -/- "rust-rts-check-vector-support.o" %>
            buildRustRts stage "ghc_rts_check_vector_support" "rts/rust/check_vector_support.rs" [] []
        buildPath -/- "rust-rts-pathdir.o" %>
            buildRustRts stage "ghc_rts_pathdir" "rts/rust/pathdir.rs" [] []
        buildPath -/- "rust-rts-posix-getenv.o" %>
            buildRustRts stage "ghc_rts_posix_getenv" "rts/rust/posix_getenv.rs" [] []
        buildPath -/- "rust-rts-profiler-json.o" %>
            buildRustRts stage "ghc_rts_profiler_json" "rts/rust/profiler_json.rs" [] []
        buildPath -/- "rust-rts-poll-slots.o" %>
            buildRustRts stage "ghc_rts_poll_slots" "rts/rust/poll_slots.rs" [] []
        buildPath -/- "rust-rts-selectbis.o" %>
            buildRustRts stage "ghc_rts_selectbis" "rts/rust/selectbis.rs" [] []
        buildPath -/- "rust-rts-spark-retain.o" %>
            buildRustRts stage "ghc_rts_spark_retain" "rts/rust/spark_retain.rs" [] []
        buildPath -/- "rust-rts-wsdeque.o" %>
            buildRustRts stage "ghc_rts_wsdeque" "rts/rust/wsdeque.rs" [] []
        buildPath -/- "libHSghc-internal-*.def" %> buildGhcInternalImportDef
        buildPath -/- "libHSghc-internal-*.dll.a" %> buildGhcInternalImportLib stage

-- | Return the Rust objects for an RTS library way.
rtsRustObjects :: Stage -> Way -> Action [FilePath]
rtsRustObjects stage way = do
    need [sourcePath -/- "Rules/Rts.hs"]
    rustc <- rtsRustCompiler stage
    if null rustc then pure [] else do
        path <- rtsBuildPath stage
        poll <- if Threaded `wayUnit` way
            then pure False
            else rtsConfigDefines path "IOMGR_BUILD_POLL"
        selectbis <- if Threaded `wayUnit` way
            then pure False
            else rtsConfigDefines path "IOMGR_BUILD_SELECTBIS"
        let flags = target (rtsContext stage) (Cabal Flags stage) [] []
        trackArgsHash flags
        rustTsanSafe <- notElem "thread-sanitizer" <$> interpret flags getArgs
        let rustDeque = rustTsanSafe
        pure $ [path -/- ("rust-rts-" ++ show way ++ ".o"), path -/- "rust-rts-prim-bits.o"]
            ++ [path -/- "rust-rts-default-hooks.o"]
            ++ [path -/- ("rust-rts-" ++ stem ++ "-" ++ show way ++ ".o")
               | (stem, _) <- vanillaNativeCrates
               , not (Threaded `wayUnit` way)
               , not (Profiling `wayUnit` way)]
            ++ [path -/- ("rust-rts-" ++ stem ++ "-" ++ show way ++ ".o")
               | stem <- vanillaAdditionalStems
               , not (Threaded `wayUnit` way)
               , not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-closure-size-" ++ show way ++ ".o" | rustTsanSafe]
            ++ [path -/- "rust-rts-mark-slop-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-heap-pointers-" ++ show way ++ ".o" | rustTsanSafe]
            ++ [path -/- "rust-rts-startup-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-apply-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-apply-scalar-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-apply-pointers-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-pap-bco-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-stack-apply-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-heapstack-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-primops-mutable-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-blackhole-queues-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-blackhole-entry-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-closure-table-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-clone-array-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-storage-alloc-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-blackhole-scheduler-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-byte-array-primops-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-io-manager-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-exception-entries-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-capability-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-message-dispatch-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-message-infos-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-constructor-primops-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-rts-main-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-gc-thread-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-capability-handoff-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-startup-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-primops-stm-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-scheduler-worker-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-thread-create-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-debugger-flags-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-timer-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-stm-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-schedule-loop-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-stable-name-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-trace-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-stm-retry-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-schedule-helpers-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-stm-lifecycle-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-aux-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-hpc-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-mvar-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-schedule-gc-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-spark-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-gc-need-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-linker-dso-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-gc-collector-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-mvar-block-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-thread-control-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-prepare-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-thread-label-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-linker-native-elf-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-gc-evac-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-todo-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-scavenge-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-mio-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-evac-special-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-evac-marked-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-evac-compact-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-evac-complex-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-scavenge-block-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-thread-metadata-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-scavenge-complex-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-scavenge-srt-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-scavenge-stack-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-evac-blackhole-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-scavenge-fun-args-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-scavenge-tso-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-scavenge-static-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-scavenge-one-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-scavenge-large-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-scavenge-weak-compact-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-mut-list-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-prepare-generations-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-compact-free-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-prim-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-heap-introspection-primops-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-spark-take-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-weak-primops-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-exception-followup-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-throw-to-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-caf-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-gc-finish-generations-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-resize-generations-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-resize-nursery-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-linker-adjustor-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-raise-async-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-finish-stats-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-return-memory-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-ap-stack-entry-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-sweep-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-compact-or-sweep-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-atomically-thunk-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-dummy-ret-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-misc-primops-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-stack-invariants-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-schedule-gc-request-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-ipe-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-trace-introspection-primops-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-gc-weak-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-resurrect-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-weak-finalizer-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-exception-core-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-raise-exception-scan-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-clone-stack-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-ctoi-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-compact-primops-simple-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-interpreter-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-remset-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-startup-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-thunk-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-compact-add-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-optional-host-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-compact-contains-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-nonmoving-tso-stack-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-mark-state-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-schedule-shutdown-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-liveness-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-mark-nonmoving-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-compact-alloc-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-sweep-bridge-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-list-threads-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-compact-fixup-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-scavenge-segment-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-scavenge-one-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-wait-io-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-fun-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-thread-pause-stack-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-nonmoving-copy-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-atomic-modify-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-closure-object-primops-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-ap-entry-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-foreign-call-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-worker-roots-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-continuation-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-caps-resize-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-rts-pause-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-fork-process-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-sweep-large-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-gc-finish-nonmoving-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-prepare-segments-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-sweep-mut-lists-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-mark-drain-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-stable-name-sweep-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-mark-fixpoint-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-nonmoving-trace-one-native-" ++ show way ++ ".o" | Threaded `wayUnit` way && not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-async-exception-primops-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-dead-slot-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-primops-decode-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-primops-array-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-alloc-array-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-task-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-top-handler-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-update-frames-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-io-manager-select-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-schedule-queue-native-" ++ show way ++ ".o" | not (Profiling `wayUnit` way)]
            ++ [path -/- "rust-rts-osthread-affinity-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-mblock-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-block-alloc-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-posix-signals-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-linker-posix-vm-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-flags-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-storage-barriers-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-thread-api-native-" ++ show way ++ ".o"]
            ++ [path -/- "rust-rts-check-vector-support.o" | rustTsanSafe]
            ++ [path -/- "rust-rts-pathdir.o" | rustTsanSafe]
            ++ [path -/- "rust-rts-posix-getenv.o" | rustTsanSafe]
            ++ [path -/- "rust-rts-profiler-json.o" | Profiling `wayUnit` way]
            ++ [path -/- "rust-rts-poll-slots.o" | poll]
            ++ [path -/- "rust-rts-selectbis.o" | selectbis && rustTsanSafe]
            ++ [path -/- "rust-rts-spark-retain.o" | Threaded `wayUnit` way]
            ++ [path -/- "rust-rts-wsdeque.o" | rustDeque]

rustRtsWayCfg :: Way -> [String]
rustRtsWayCfg way = concat
    [ if Threaded `wayUnit` way then ["--cfg", "ghc_rts_threaded"] else []
    , if Debug `wayUnit` way then ["--cfg", "ghc_rts_debug"] else []
    , if Profiling `wayUnit` way then ["--cfg", "ghc_rts_profiling"] else []
    , if Dynamic `wayUnit` way then ["--cfg", "ghc_rts_dynamic"] else []
    ]

-- | Check an RTS feature macro in the generated configuration.
rtsConfigDefines :: FilePath -> String -> Action Bool
rtsConfigDefines path name = do
    autoconf <- readFile' (path -/- "include/ghcautoconf.h")
    pure $ any ((== ["#define", name, "1"]) . words) (lines autoconf)

-- | Compile a Rust RTS crate to a PIC object.
buildRustRts :: Stage -> String -> FilePath -> [FilePath] -> [String] -> FilePath -> Action ()
buildRustRts = buildRustRtsWithEnv []

buildRustRtsWithEnv :: [CmdOption] -> Stage -> String -> FilePath -> [FilePath] -> [String] -> FilePath -> Action ()
buildRustRtsWithEnv env stage crate source modules extraArgs output = do
    rustc <- rtsRustCompiler stage
    when (null rustc) $ fail "The Rust RTS requires --enable-rust-rts."
    _ <- setting RustRtsCompilerVersion
    need [sourcePath -/- "Rules/Rts.hs"]
    need (rustc : source : modules)
    createDirectory (takeDirectory output)
    prog <- exeSpawnPath rustc
    cmdExe prog env $
        [ "--edition=2024", "--crate-name=" ++ crate, "--crate-type=lib"
        , "--target=x86_64-unknown-linux-gnu", "--emit=obj"
        , "-Cpanic=abort", "-Crelocation-model=pic", "-Ccodegen-units=1"
        , "-Copt-level=2", "-o", output, source
        ] ++ extraArgs

-- | Decode a size from one line of POSIX nm output with decimal values.
parseRustLayoutConstant :: String -> Action String
parseRustLayoutConstant line = case words line of
    [symbol, _kind, _address, rawSize]
        | Just typedName <- stripPrefix "ghc_rust_" symbol
        , (ty, '_':name) <- break (== '_') typedName
        , ty `elem` ["u32", "usize"]
        , [(size, "")] <- reads rawSize
        , size > (0 :: Integer)
        -> pure $ "const " ++ name ++ ": " ++ ty ++ " = " ++ show (size - 1) ++ ";"
    _ -> fail $ "Invalid Rust layout constant in target nm output: " ++ line

buildGhcInternalImportDef :: FilePath -> Action ()
buildGhcInternalImportDef target = do
    templateIn <- readFile' "rts/win32/libHSghc-internal.def.in"
    let dllName = takeFileName target -<.> "dll"
        templateOut = replace "@GhcInternalDll@" dllName templateIn
    writeFileAtomic target templateOut

buildGhcInternalImportLib :: Stage -> FilePath -> Action ()
buildGhcInternalImportLib stg target = do
    let input = dropExtensions (dropExtension target) <.> "def" -- the .def file
        output = target -- the .dll.a import lib
    need [input]
    runBuilder (Dlltool stg) ["-d", input, "-l", output] [input] [output]
