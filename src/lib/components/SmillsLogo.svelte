<script lang="ts">
  interface Props {
    size?: number | string;
    class?: string;
    alt?: string;
  }

  let { size = undefined, class: className = '', alt = 'Smills' }: Props = $props();
</script>

<svg
  xmlns="http://www.w3.org/2000/svg"
  viewBox="0 0 39 39"
  fill="none"
  width={size}
  height={size}
  class={className}
  role={alt ? 'img' : undefined}
  aria-label={alt || undefined}
  aria-hidden={alt ? undefined : true}
>
  <path
    fill="#000000"
    d="M10.5 0H28.5C35.8 0 39 3.2 39 10.5V28.5C39 35.8 35.8 39 28.5 39H10.5C3.2 39 0 35.8 0 28.5V10.5C0 3.2 3.2 0 10.5 0Z"
  />
  <path
    fill="#FFFFFF"
    d="M14 4H17V5H18V6H19V9H18V10H17V11H14V10H13V9H12V6H13V5H14Z M3 8H5V9H6V11H5V15H6V20H7V22H8V23H9V24H10V25H11V26H12V27H14V28H16V29H19V30H28V29H30V28H32V27H33V26H36V28H35V29H34V30H33V31H30V32H28V33H17V32H14V31H12V30H10V29H9V28H8V27H7V26H6V25H5V22H4V20H3V16H2V10H3Z M28 13H32V14H34V15H35V16H36V17H37V19H36V20H34V18H33V17H31V16H29V17H28V16H27V14H28Z"
  />
</svg>
