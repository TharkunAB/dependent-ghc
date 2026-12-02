{-# LANGUAGE DependentTypes, LinearTypes, TemplateHaskell #-}
module NativeTHForEachReifyLinearFail where

import Language.Haskell.TH (Info (VarI), reify)

data Tag (b :: Bool) = MkTag

direct :: foreach (b %1 :: Bool) -> (Tag b, Bool)
direct b = (MkTag, b)

$(pure [])

reified :: $(do VarI _ ty _ <- reify 'direct; pure ty)
reified b = (MkTag, b)
