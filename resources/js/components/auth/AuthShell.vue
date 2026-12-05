<script setup lang="ts">
import { computed } from 'vue'
import { usePage } from '@inertiajs/vue3'
import ApplicationLogo from '../ui/ApplicationLogo.vue'
import AuthSessionStatus from '../ui/AuthSessionStatus.vue'

/**
 * Logo + heading on the left, the brand image or video
 * on the right — the shared shell of the guest auth screens.
 */
withDefaults(defineProps<{ title?: string | null; description?: string | null; status?: string | null }>(), {
    title: null,
    description: null,
    status: null,
})

const page = usePage<any>()
const backgroundImage = computed<string | null>(() => page.props.noerd?.branding?.authBackgroundImage ?? null)
const backgroundVideo = computed<string | null>(() => page.props.noerd?.branding?.authBackgroundVideo ?? null)

const backgroundVideoType = computed<string | undefined>(() => page.props.noerd?.branding?.authBackgroundVideoType ?? undefined)
</script>

<template>
    <div class="flex min-h-[calc(100dvh_-_var(--environment-banner-height,0px))] items-stretch">
        <div class="flex flex-1 flex-col justify-center px-4 py-12 sm:px-6 lg:flex-none lg:px-20 xl:px-24">
            <div class="mx-auto w-full max-w-sm lg:w-96">
                <div>
                    <ApplicationLogo class="h-10 w-auto" />
                    <div v-if="title" class="mt-8 text-2xl/9 font-bold tracking-tight text-gray-900">
                        {{ title }}
                    </div>
                    <p v-if="description" class="mt-2 text-sm/6 text-gray-500">
                        {{ description }}
                    </p>
                </div>

                <AuthSessionStatus class="mt-6" :status="status" />

                <div class="mt-10">
                    <slot />
                </div>
            </div>
        </div>
        <div class="relative hidden w-0 flex-1 bg-black lg:block">
            <img v-if="backgroundImage" :src="backgroundImage" alt="" class="absolute inset-0 size-full object-cover" />
            <!-- The image stays underneath: it shows while the video loads, when the browser cannot play it and under reduced motion. -->
            <video
                v-if="backgroundVideo"
                autoplay
                muted
                loop
                playsinline
                preload="auto"
                aria-hidden="true"
                :poster="backgroundImage ?? undefined"
                class="absolute inset-0 size-full object-cover motion-reduce:hidden"
            >
                <source :src="backgroundVideo" :type="backgroundVideoType" />
            </video>
        </div>
    </div>
</template>
