{-# LANGUAGE DataKinds #-}
{-# LANGUAGE DependentTypes #-}
module RetainedConUnpackFail where

import Data.Proxy (Proxy)

data Nat = Z | S Nat

data BadUnpack where
  MkBadUnpack :: foreach (n :: Nat) -> {-# UNPACK #-} !Int -> Proxy n -> BadUnpack
