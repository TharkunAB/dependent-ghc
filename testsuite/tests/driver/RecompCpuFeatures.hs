{-# LANGUAGE CPP #-}

module RecompCpuFeatures where

data Features = Baseline
#ifdef __VAES__
              | VAES
#endif
#ifdef __AVX512F__
              | AVX512F
#endif
#ifdef __AVX512VBMI2__
              | AVX512VBMI2
#endif
#ifdef __AVX512BW__
              | AVX512BW
#endif
