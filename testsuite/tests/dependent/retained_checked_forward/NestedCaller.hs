{-# LANGUAGE DependentTypes #-}
module NestedCaller (earlier (..), known (..), computed (..), ordered (..)) where

import NestedProvider (Ix, Out, invert (..), produce (..), producePair (..), seed (..))

earlier :: foreach (b :: Bool) -> Ix b -> Out b
earlier b x = produce @b x

known :: foreach (b :: Bool) -> Ix b -> Out b
known b x = produce @b (seed @b x)

computed :: foreach (b :: Bool) -> Ix b -> Out b
computed b x = produce @b (seed @b (invert @b x))

ordered :: foreach (b :: Bool) -> Ix b -> Ix b -> Out b
ordered b x y = producePair @b (seed @b x) (seed @b y)
