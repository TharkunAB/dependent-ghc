{-# LANGUAGE CPP #-}
{-# LANGUAGE MagicHash #-}

module Avx512Failure where

import GHC.Prim

-- | Compile one operation at a time to isolate its diagnostic.
#if defined(PROBE_CONFLICT)
probe x = vpconflictd# x
#elif defined(PROBE_SHUFBIT)
probe x y = vpshufbitqmb# x y
#elif defined(PROBE_MULB)
probe x y = vgf2p8mulb# x y
#elif defined(PROBE_COMPRESSB)
probe m x = vpcompressb# m x
#elif defined(PROBE_COMPRESSW)
probe m x = vpcompressw# m x
#elif defined(PROBE_EXPANDB)
probe m x = vpexpandb# m x
#elif defined(PROBE_EXPANDW)
probe m x = vpexpandw# m x
#elif defined(PROBE_FUNNEL)
probe x y n = vpshldvq# x y n
#elif defined(PROBE_AESENC)
probe x y = vaesenc# x y
#elif defined(PROBE_RANGE)
probe x y z = vpternlogq# x y z 256#
#elif defined(PROBE_DYNAMIC)
probe x y z n = vpternlogq# x y z n
#endif
