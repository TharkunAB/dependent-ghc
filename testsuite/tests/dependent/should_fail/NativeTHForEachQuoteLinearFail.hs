{-# LANGUAGE DependentTypes, LinearTypes, TemplateHaskell #-}
module NativeTHForEachQuoteLinearFail where

quoted :: $([t| foreach (b %1 :: Bool) -> Bool |])
quoted b = b
