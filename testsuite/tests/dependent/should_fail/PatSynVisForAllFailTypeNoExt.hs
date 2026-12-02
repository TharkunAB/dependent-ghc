{-# LANGUAGE PatternSynonyms #-}
module PatSynVisForAllFailTypeNoExt where

-- (type x) on a pattern synonym LHS requires ExplicitNamespaces.
pattern P (type x) = Just x
