{-# LANGUAGE RequiredTypeArguments #-}
module ArrowCaseArmAmbiguity where

f x = case x of { a -> b -> c }
