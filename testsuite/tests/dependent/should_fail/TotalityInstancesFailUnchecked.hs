-- Provider module compiled without -fwrite-totality so its instance stays
-- unchecked in importing modules.
module TotalityInstancesFailUnchecked
  ( UncheckedArg (..)
  , UncheckedCls (..)
  ) where

data UncheckedArg = UncheckedArg

class UncheckedCls a where
  uncheckedOp :: a -> a

instance UncheckedCls UncheckedArg where
  uncheckedOp x = x
