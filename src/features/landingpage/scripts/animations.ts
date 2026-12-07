import gsap from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import { $$ } from "@/libs/dom"

gsap.registerPlugin(ScrollTrigger)

export function initLandingAnimations(): void {
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches
  if (reduced) return

  // Hero entrance choreography
  const heroItems = $$<HTMLElement>('[data-gsap="hero"]')
  if (heroItems.length > 0) {
    gsap.fromTo(
      heroItems,
      { y: 20, opacity: 0 },
      {
        y: 0,
        opacity: 1,
        duration: 0.65,
        stagger: 0.08,
        ease: "power3.out",
        clearProps: "transform,opacity"
      }
    )
  }

  // Hero Terminal frame reveal
  const terminalFrame = $$<HTMLElement>('[data-gsap="terminal"]')
  if (terminalFrame.length > 0) {
    gsap.fromTo(
      terminalFrame,
      { y: 28, opacity: 0, scale: 0.985 },
      {
        y: 0,
        opacity: 1,
        scale: 1,
        duration: 0.8,
        delay: 0.16,
        ease: "power3.out",
        clearProps: "transform,opacity"
      }
    )
  }

  // Section scroll reveals
  $$<HTMLElement>('[data-gsap="reveal"]').forEach((el) => {
    gsap.fromTo(
      el,
      { y: 24, opacity: 0 },
      {
        y: 0,
        opacity: 1,
        duration: 0.65,
        ease: "power3.out",
        clearProps: "transform,opacity",
        scrollTrigger: {
          trigger: el,
          start: "top 85%",
          once: true
        }
      }
    )
  })

  // Staggered cards / rows
  $$<HTMLElement>('[data-gsap="stagger-group"]').forEach((group) => {
    const items = $$<HTMLElement>('[data-gsap="stagger-item"]', group)
    if (items.length === 0) return
    gsap.fromTo(
      items,
      { y: 18, opacity: 0 },
      {
        y: 0,
        opacity: 1,
        duration: 0.55,
        stagger: 0.07,
        ease: "power2.out",
        clearProps: "transform,opacity",
        scrollTrigger: {
          trigger: group,
          start: "top 84%",
          once: true
        }
      }
    )
  })

  // Animated horizontal performance bars
  $$<HTMLElement>('[data-gsap="bar"]').forEach((bar) => {
    gsap.fromTo(
      bar,
      { scaleX: 0, transformOrigin: "left center" },
      {
        scaleX: 1,
        duration: 0.85,
        ease: "power3.out",
        scrollTrigger: {
          trigger: bar,
          start: "top 88%",
          once: true
        }
      }
    )
  })

  // Animated KPI counters
  $$<HTMLElement>('[data-gsap="counter"]').forEach((el) => {
    const target = Number(el.dataset.target ?? "0")
    const decimals = Number(el.dataset.decimals ?? "0")
    const suffix = el.dataset.suffix ?? ""
    const state = { val: 0 }

    gsap.to(state, {
      val: target,
      duration: 1.0,
      ease: "power3.out",
      scrollTrigger: {
        trigger: el,
        start: "top 88%",
        once: true
      },
      onUpdate: () => {
        el.textContent = `${state.val.toFixed(decimals)}${suffix}`
      }
    })
  })
}
