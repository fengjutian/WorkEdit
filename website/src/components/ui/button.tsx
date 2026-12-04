import { Slot } from "@radix-ui/react-slot";
import { cva } from "class-variance-authority";
import type { ComponentProps } from "react";

const buttonVariants = cva("button", {
  variants: { variant: { default: "button-primary", outline: "button-outline" } },
  defaultVariants: { variant: "default" },
});

export function Button({ asChild, variant, className, ...props }: ComponentProps<"button"> & {
  asChild?: boolean;
  variant?: "default" | "outline";
}) {
  const Component = asChild ? Slot : "button";
  return <Component className={buttonVariants({ variant, className })} {...props} />;
}
